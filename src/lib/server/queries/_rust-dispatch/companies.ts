// Rust domain: crates/api/src/companies.rs. Split out of the former _rust-dispatch.ts.

import type { InternalCaller } from '$lib/server/api-client';
import { ConflictError } from '$lib/server/errors';
import type {
	Company,
	InsertCompany,
	UpdateCompany,
	UserWithCompany,
} from '$lib/types';
import type { PaginatedResult, PaginationParams } from '../pagination';
import { internalJson, internalJsonOrNull, isInternalApiError, filtersToQueryString, normalizeBody, companyConflictAware } from './shared';

// -----
// companies — admin surface + client-can-read-own-company. The Rust
// handlers enforce the client scoping (404 on cross-company read);
// the dispatcher only forwards.
// -----

/** GET /api/companies — ordered `name ASC` on the server. */
export async function getCompanies(
	opts: { includeInactive?: boolean } = {},
	caller: InternalCaller
): Promise<Company[]> {
	const qs = filtersToQueryString({ include_inactive: opts.includeInactive });
	return internalJson<Company[]>(`/api/companies${qs}`, caller);
}

/** GET /api/companies/paginated — admin-only paginated list. */
export async function getCompaniesPaginated(
	opts: { includeInactive?: boolean; search?: string },
	pagination: PaginationParams,
	caller: InternalCaller
): Promise<PaginatedResult<Company>> {
	const qs = filtersToQueryString({
		include_inactive: opts.includeInactive,
		search: opts.search,
		page: pagination.page,
		per_page: pagination.perPage,
	});
	return internalJson<PaginatedResult<Company>>(`/api/companies/paginated${qs}`, caller);
}

/** GET /api/companies/:id — 404 → null (preserves TS semantics). */
export async function getCompanyById(
	id: string,
	caller: InternalCaller
): Promise<Company | null> {
	return internalJsonOrNull<Company>(`/api/companies/${id}`, caller);
}

/** GET /api/companies/by-name?name=… — case-insensitive, 404 → null. */
export async function getCompanyByName(
	name: string,
	caller: InternalCaller
): Promise<Company | null> {
	const qs = filtersToQueryString({ name });
	return internalJsonOrNull<Company>(`/api/companies/by-name${qs}`, caller);
}

/** GET /api/companies/:id/users — users ordered `email ASC`, company embedded. */
export async function getUsersByCompany(
	companyId: string,
	caller: InternalCaller
): Promise<UserWithCompany[]> {
	return internalJson<UserWithCompany[]>(`/api/companies/${companyId}/users`, caller);
}

/** POST /api/companies — 409 → ConflictError with the SQL-path message. */
export async function createCompany(
	data: InsertCompany,
	caller: InternalCaller
): Promise<Company> {
	return companyConflictAware<Company>('/api/companies', caller, {
		method: 'POST',
		body: JSON.stringify(normalizeBody(data as unknown as Record<string, unknown>))
	});
}

/**
 * PATCH /api/companies/:id — 404 → null, 409 → ConflictError. The SQL
 * path returned `null` on missed id; preserve that contract.
 */
export async function updateCompany(
	id: string,
	data: UpdateCompany,
	caller: InternalCaller
): Promise<Company | null> {
	try {
		return await internalJson<Company>(`/api/companies/${id}`, caller, {
			method: 'PATCH',
			body: JSON.stringify(normalizeBody(data as unknown as Record<string, unknown>))
		});
	} catch (err) {
		if (isInternalApiError(err) && err.status === 404) return null;
		if (isInternalApiError(err) && err.status === 409) {
			throw new ConflictError('A company with this name already exists');
		}
		throw err;
	}
}

/**
 * POST /api/companies/:id/deactivate — soft delete. The TS path flipped
 * `active = false` via `updateCompany`; the Rust service exposes a
 * dedicated endpoint. 404 → null preserves the SQL-path contract.
 */
export async function deactivateCompany(
	id: string,
	caller: InternalCaller
): Promise<Company | null> {
	return internalJsonOrNull<Company>(`/api/companies/${id}/deactivate`, caller, {
		method: 'POST',
	});
}
