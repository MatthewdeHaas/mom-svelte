// Rust domain: crates/api/src/admins.rs. Split out of the former _rust-dispatch.ts.

import type { InternalCaller } from '$lib/server/api-client';
import { internalJson } from './shared';

// -------------------------------------------------------------------
// Admin management — `/api/admins`. Role changes only; owner-gated.
// The team page creates the login itself (see admin/team/+page.server.ts).
// -------------------------------------------------------------------

export interface AdminUser {
	id: string;
	email: string;
	name: string;
	createdAt: string;
}

export interface GrantedAdmin extends AdminUser {
	created: boolean;
}

/** GET /api/admins — current admin users, oldest first. */
export async function listAdmins(caller: InternalCaller): Promise<AdminUser[]> {
	return internalJson<AdminUser[]>('/api/admins', caller);
}

/** POST /api/admins — make `email` an admin (creates the user row if needed). */
export async function grantAdmin(email: string, caller: InternalCaller): Promise<GrantedAdmin> {
	return internalJson<GrantedAdmin>('/api/admins', caller, {
		method: 'POST',
		body: JSON.stringify({ email })
	});
}

/** DELETE /api/admins/:id — demote to a regular user. */
export async function revokeAdmin(id: string, caller: InternalCaller): Promise<void> {
	await internalJson<void>(`/api/admins/${encodeURIComponent(id)}`, caller, { method: 'DELETE' });
}

/** GET /api/admins/me — whether the caller is the owner (UI hint only). */
export async function getAdminMe(caller: InternalCaller): Promise<{ is_owner: boolean }> {
	return internalJson<{ is_owner: boolean }>('/api/admins/me', caller);
}
