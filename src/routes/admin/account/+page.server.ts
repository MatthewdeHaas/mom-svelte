import { fail } from '@sveltejs/kit';
import type { Actions } from './$types';
import { auth } from '$lib/server/auth';

// Mirrors `emailAndPassword.minPasswordLength` in src/lib/server/auth.ts.
// Better Auth enforces it too; checking here gives a clearer message.
const MIN_PASSWORD_CHARS = 10;

export const actions: Actions = {
	// Change the signed-in user's own password. Better Auth verifies the
	// current password and hashes the new one. Other sessions are revoked
	// afterwards, while this one stays signed in.
	changePassword: async ({ request }) => {
		const form = await request.formData();
		const currentPassword = String(form.get('currentPassword') ?? '');
		const newPassword = String(form.get('newPassword') ?? '');
		const confirmPassword = String(form.get('confirmPassword') ?? '');

		if (!currentPassword) {
			return fail(422, { action: 'changePassword', error: 'Enter your current password' });
		}
		if (newPassword.length < MIN_PASSWORD_CHARS) {
			return fail(422, {
				action: 'changePassword',
				error: `New password must be at least ${MIN_PASSWORD_CHARS} characters`
			});
		}
		if (newPassword !== confirmPassword) {
			return fail(422, { action: 'changePassword', error: 'New passwords do not match' });
		}
		if (newPassword === currentPassword) {
			return fail(422, {
				action: 'changePassword',
				error: 'Choose a password different from your current one'
			});
		}

		try {
			await auth.api.changePassword({
				body: { currentPassword, newPassword, revokeOtherSessions: false },
				headers: request.headers
			});
		} catch (err) {
			// Better Auth's APIError carries the machine code in `body.code`;
			// `message` is not always populated, so match on the code first.
			const body = (err as { body?: { code?: string; message?: string } }).body;
			const code = body?.code ?? '';
			const message = body?.message || (err instanceof Error ? err.message : '');
			if (code === 'INVALID_PASSWORD' || /invalid password/i.test(message)) {
				return fail(400, { action: 'changePassword', error: 'Current password is incorrect' });
			}
			if (code === 'PASSWORD_TOO_SHORT') {
				return fail(422, {
					action: 'changePassword',
					error: `New password must be at least ${MIN_PASSWORD_CHARS} characters`
				});
			}
			return fail(400, { action: 'changePassword', error: message || 'Could not change password' });
		}

		// Sign out every other device. Failure here doesn't undo the change.
		let otherSessionsRevoked = true;
		try {
			await auth.api.revokeOtherSessions({ headers: request.headers });
		} catch {
			otherSessionsRevoked = false;
		}

		return { action: 'changePassword' as const, success: true, otherSessionsRevoked };
	}
};
