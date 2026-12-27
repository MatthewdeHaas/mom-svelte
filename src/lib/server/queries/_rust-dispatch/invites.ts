// Rust domain: crates/api/src/invites.rs. Split out of the former _rust-dispatch.ts.

import type { InternalCaller } from '$lib/server/api-client';
import type {
	Invite,
	InsertInvite,
} from '$lib/types';
import { internalJson, internalJsonOrNull, isInternalApiError, filtersToQueryString, normalizeBody } from './shared';

// -----
// invites — admin-only; the Rust side 403s client callers.
// -----

/** GET /api/invites/by-token?token=… — 404 → null to preserve TS semantics. */
export async function getInviteByToken(
	token: string,
	caller: InternalCaller
): Promise<Invite | null> {
	const qs = filtersToQueryString({ token });
	return internalJsonOrNull<Invite>(`/api/invites/by-token${qs}`, caller);
}

/** GET /api/invites?company_id=… — ordered `created_at DESC` on the server. */
export async function getInvitesByCompany(
	companyId: string,
	caller: InternalCaller
): Promise<Invite[]> {
	const qs = filtersToQueryString({ company_id: companyId });
	return internalJson<Invite[]>(`/api/invites${qs}`, caller);
}

/** POST /api/invites — Rust handler lowercases + trims the email. */
export async function createInvite(
	data: InsertInvite,
	caller: InternalCaller
): Promise<Invite> {
	return internalJson<Invite>('/api/invites', caller, {
		method: 'POST',
		body: JSON.stringify(normalizeBody(data as unknown as Record<string, unknown>))
	});
}

/**
 * POST /api/invites/:id/mark-used. The SQL path was silent on missing
 * ids (no row-count check); Rust returns 404. Swallow 404 to preserve
 * the void-no-op contract.
 */
export async function markInviteUsed(id: string, caller: InternalCaller): Promise<void> {
	try {
		await internalJson<void>(`/api/invites/${id}/mark-used`, caller, { method: 'POST' });
	} catch (err) {
		if (isInternalApiError(err) && err.status === 404) return;
		throw err;
	}
}

/** POST /api/invites/:id/revoke — same semantics as mark-used (SQL identical). */
export async function revokeInvite(id: string, caller: InternalCaller): Promise<void> {
	try {
		await internalJson<void>(`/api/invites/${id}/revoke`, caller, { method: 'POST' });
	} catch (err) {
		if (isInternalApiError(err) && err.status === 404) return;
		throw err;
	}
}

// -----
// invites — public (HMAC-gated, no admin check). Powers the
// invite-landing flow at `routes/invite/[token]/+page.server.ts`,
// where the user is anonymous or a newly-authenticated client. The
// token's 128-bit entropy is the authorization boundary.
// -----

/**
 * GET /api/invites/by-token/public?token=… — same shape as the
 * admin-only `getInviteByToken` but accepts any authenticated internal
 * caller (admin OR client). 404 → null preserves the TS-era contract.
 */
export async function getInviteByTokenPublic(
	token: string,
	caller: InternalCaller
): Promise<Invite | null> {
	const qs = filtersToQueryString({ token });
	return internalJsonOrNull<Invite>(`/api/invites/by-token/public${qs}`, caller);
}

/**
 * POST /api/invites/consume-by-token — atomic token-scoped consume.
 * Verifies unused + unexpired, stamps `used_at`, returns `{id,
 * company_id}` in one SQL statement so a client can't race its own
 * request. Returns `null` on 404 — unknown token, already used, OR
 * expired, deliberately indistinguishable (not an existence oracle).
 */
export async function consumeInviteByToken(
	token: string,
	caller: InternalCaller
): Promise<{ id: string; company_id: string } | null> {
	return internalJsonOrNull<{ id: string; company_id: string }>(
		'/api/invites/consume-by-token',
		caller,
		{
			method: 'POST',
			body: JSON.stringify({ token })
		}
	);
}
