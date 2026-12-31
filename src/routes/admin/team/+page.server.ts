import { fail } from '@sveltejs/kit';
import { z } from 'zod';
import type { Actions, PageServerLoad } from './$types';
import {
	filtersToQueryString,
	getAdminMe,
	grantAdmin,
	internalJson,
	isInternalApiError,
	listAdmins,
	revokeAdmin
} from '$lib/server/queries/_rust-dispatch';
import { callerFromLocals } from '$lib/server/api-client';
import { auth } from '$lib/server/auth';
import { parseFormData } from '$lib/server/form';
import { generatePassword } from '$lib/utils/generate-password';

const AddSchema = z.object({
	email: z
		.string()
		.email('A valid email address is required')
		.transform((v) => v.toLowerCase().trim())
});

export const load: PageServerLoad = async ({ locals }) => {
	const caller = callerFromLocals(locals);
	const [admins, me] = await Promise.all([listAdmins(caller), getAdminMe(caller)]);
	return { admins, meId: locals.user?.id ?? null, isOwner: me.is_owner };
};

export const actions: Actions = {
	// Owner only (enforced in Rust before anything is written).
	//
	// New email: Rust creates the admin row, then we attach a credential
	// account with a generated password. The password is returned once and
	// never stored in cleartext, matching the company "create user" flow.
	//
	// Existing email: promote in place. The account keeps its current login.
	add: async ({ request, locals }) => {
		const caller = callerFromLocals(locals);
		const form = await request.formData();
		const parsed = parseFormData(AddSchema, form);
		if (!parsed.success) {
			return fail(422, {
				action: 'add' as const,
				error: Object.values(parsed.errors)[0] ?? 'Invalid email'
			});
		}
		const { email } = parsed.data;

		try {
			let existing: { id: string } | null = null;
			try {
				existing = await internalJson<{ id: string }>(
					`/api/users/by-email${filtersToQueryString({ email })}`,
					caller,
					{ requestId: locals.requestId }
				);
			} catch (err) {
				if (!(isInternalApiError(err) && err.status === 404)) throw err;
			}

			// Grant first: this is the owner check. Nothing is written to
			// Better Auth if it refuses.
			const granted = await grantAdmin(email, caller);

			if (existing) {
				return { action: 'add' as const, success: true, email, created: false, password: null };
			}

			const ctx = await auth.$context;
			const password = generatePassword();
			const hashed = await ctx.password.hash(password);
			await ctx.internalAdapter.linkAccount({
				accountId: granted.id,
				providerId: 'credential',
				password: hashed,
				userId: granted.id
			});

			return { action: 'add' as const, success: true, email, created: true, password };
		} catch (err) {
			if (isInternalApiError(err)) {
				return fail(err.status, { action: 'add', error: err.message });
			}
			throw err;
		}
	},

	// Owner only. Rust enforces the owner check, the self-revoke guard and
	// the last-admin guard.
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
