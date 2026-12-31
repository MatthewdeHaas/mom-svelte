// Rust domain: crates/api/src/allergens.rs. Split out of the former _rust-dispatch.ts.

import type { InternalCaller } from '$lib/server/api-client';
import { ConflictError } from '$lib/server/errors';
import type { Allergen, InsertAllergen } from '$lib/types';
import {
	internalJson,
	internalJsonOrNull,
	isInternalApiError,
	filtersToQueryString,
	normalizeBody,
	allergenConflictAware
} from './shared';

// -----
// allergens — reads are open to any authenticated caller (the client
// roster detail page needs the list for its checkbox grid); writes
// (create/update/delete) are admin-only and 403 for clients Rust-side.
// -----

/** GET /api/allergens — ordered `name ASC` on the server. */
export async function getAllergens(caller: InternalCaller): Promise<Allergen[]> {
	return internalJson<Allergen[]>('/api/allergens', caller);
}

/** GET /api/allergens/:id — 404 → null. */
export async function getAllergenById(
	id: string,
	caller: InternalCaller
): Promise<Allergen | null> {
	return internalJsonOrNull<Allergen>(`/api/allergens/${id}`, caller);
}

/** GET /api/allergens/by-name?name=… — case-insensitive, 404 → null. */
export async function getAllergenByName(
	name: string,
	caller: InternalCaller
): Promise<Allergen | null> {
	const qs = filtersToQueryString({ name });
	return internalJsonOrNull<Allergen>(`/api/allergens/by-name${qs}`, caller);
}

/** POST /api/allergens — 409 → ConflictError with the SQL-path message. */
export async function createAllergen(
	data: InsertAllergen,
	caller: InternalCaller
): Promise<Allergen> {
	return allergenConflictAware<Allergen>('/api/allergens', caller, {
		method: 'POST',
		body: JSON.stringify(normalizeBody(data as unknown as Record<string, unknown>))
	});
}

/**
 * PATCH /api/allergens/:id — 404 → null, 409 → ConflictError. The SQL
 * path returned `null` on missed id; preserve that contract.
 */
export async function updateAllergen(
	id: string,
	data: InsertAllergen,
	caller: InternalCaller
): Promise<Allergen | null> {
	try {
		return await internalJson<Allergen>(`/api/allergens/${id}`, caller, {
			method: 'PATCH',
			body: JSON.stringify(normalizeBody(data as unknown as Record<string, unknown>))
		});
	} catch (err) {
		if (isInternalApiError(err) && err.status === 404) return null;
		if (isInternalApiError(err) && err.status === 409) {
			throw new ConflictError('An allergen with this name already exists');
		}
		throw err;
	}
}

/**
 * GET /api/allergens/:id/ref-count — returns `{ ingredients, persons }`
 * as JSON numbers. Rust emits `i64`, serde writes a bare JSON number,
 * so decoding straight to `number` is lossless for anything short of
 * 2^53 references (unreachable).
 */
export async function getAllergenRefCount(
	id: string,
	caller: InternalCaller
): Promise<{ ingredients: number; persons: number }> {
	return internalJson<{ ingredients: number; persons: number }>(
		`/api/allergens/${id}/ref-count`,
		caller
	);
}

/**
 * DELETE /api/allergens/:id — 204 on success, 404 when nothing matched.
 * SQL path returned `boolean`; preserve by mapping 404 → false.
 */
export async function deleteAllergen(id: string, caller: InternalCaller): Promise<boolean> {
	try {
		await internalJson<void>(`/api/allergens/${id}`, caller, { method: 'DELETE' });
		return true;
	} catch (err) {
		if (isInternalApiError(err) && err.status === 404) return false;
		throw err;
	}
}
