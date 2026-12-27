import { fail } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import {
	grantAdmin,
	isInternalApiError,
	listAdmins,
	revokeAdmin
} from '$lib/server/queries/_rust-dispatch';
import { callerFromLocals } from '$lib/server/api-client';
import { auth } from '$lib/server/auth';

export const load: PageServerLoad = async ({ locals }) => {
	const caller = callerFromLocals(locals);
	const admins = await listAdmins(caller);
	return { admins, meId: locals.user?.id ?? null };
};

export const actions: Actions = {
	// Grant admin, then email a sign-in link via Better Auth. The row is
	// committed before the email is attempted, so a mail failure leaves
	// the admin in place and the page says so.
	add: async ({ request, locals }) => {
		const caller = callerFromLocals(locals);
		const email = String((await request.formData()).get('email') ?? '').trim();
		try {
			const granted = await grantAdmin(email, caller);

			let emailSent = true;
			let emailError: string | null = null;
			try {
				await auth.api.signInMagicLink({
					body: { email: granted.email, callbackURL: '/admin/dashboard' },
					headers: request.headers
				});
			} catch (err) {
				emailSent = false;
				emailError = err instanceof Error ? err.message : 'unknown error';
			}

			return {
				action: 'add' as const,
				success: true,
				email: granted.email,
				created: granted.created,
				emailSent,
				emailError
			};
		} catch (err) {
			if (isInternalApiError(err)) {
				return fail(err.status, { action: 'add', error: err.message });
			}
			throw err;
		}
	},

	remove: async ({ request, locals }) => {
		const caller = callerFromLocals(locals);
		const id = String((await request.formData()).get('id') ?? '');
		try {
			await revokeAdmin(id, caller);
			return { action: 'remove' as const, success: true };
		} catch (err) {
			if (isInternalApiError(err)) {
				return fail(err.status, { action: 'remove', error: err.message });
			}
			throw err;
		}
	}
};
