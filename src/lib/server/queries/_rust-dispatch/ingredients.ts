// Rust domain: crates/api/src/ingredients.rs. Split out of the former _rust-dispatch.ts.

import type { InternalCaller } from '$lib/server/api-client';
import { ConflictError } from '$lib/server/errors';
import type { PaginatedResult, PaginationParams } from '../pagination';
import { internalJson, internalJsonOrNull, isInternalApiError, filtersToQueryString, normalizeBody, ingredientConflictAware } from './shared';

// -------------------------------------------------------------------
// INGREDIENTS — admin-only master data
//
// Rust owns these end-to-end: `require_admin` on every handler, 403
// for clients. Wire shapes match TS types field-for-field (snake_case
// everywhere). Conflicts translate `409 → ConflictError('An
// ingredient with this name already exists')` on both create + update.
// 404 → null for id-scoped reads + idempotent soft-delete. The
// `setIngredientAllergens` call previously accepted a `PoolClient` to
// compose with outer transactions; no in-repo caller uses that
// capability, so the dispatcher takes `allergenIds` directly.
// -------------------------------------------------------------------

import type {
	Ingredient,
	InsertIngredient,
	UpdateIngredient,
	IngredientWithAllergens,
} from '$lib/types';

export async function getIngredients(
	opts: { includeInactive?: boolean } = {},
	caller: InternalCaller,
): Promise<Ingredient[]> {
	const qs = filtersToQueryString({ include_inactive: opts.includeInactive });
	return internalJson<Ingredient[]>(`/api/ingredients${qs}`, caller);
}

export async function getIngredientNames(caller: InternalCaller): Promise<string[]> {
	return internalJson<string[]>('/api/ingredients/names', caller);
}

export async function getIngredientById(
	id: string,
	opts: { includeInactive?: boolean } = {},
	caller: InternalCaller,
): Promise<Ingredient | null> {
	const qs = filtersToQueryString({ include_inactive: opts.includeInactive });
	return internalJsonOrNull<Ingredient>(`/api/ingredients/${id}${qs}`, caller);
}

export async function getIngredientWithAllergens(
	id: string,
	opts: { includeInactive?: boolean } = {},
	caller: InternalCaller,
): Promise<IngredientWithAllergens | null> {
	const qs = filtersToQueryString({ include_inactive: opts.includeInactive });
	return internalJsonOrNull<IngredientWithAllergens>(
		`/api/ingredients/${id}/with-allergens${qs}`,
		caller,
	);
}

export async function getIngredientsWithAllergens(
	opts: { includeInactive?: boolean } = {},
	caller: InternalCaller,
): Promise<IngredientWithAllergens[]> {
	const qs = filtersToQueryString({ include_inactive: opts.includeInactive });
	return internalJson<IngredientWithAllergens[]>(`/api/ingredients/with-allergens${qs}`, caller);
}

export async function getIngredientsWithAllergensPaginated(
	opts: { includeInactive?: boolean; search?: string },
	pagination: PaginationParams,
	caller: InternalCaller,
): Promise<PaginatedResult<IngredientWithAllergens>> {
	const qs = filtersToQueryString({
		include_inactive: opts.includeInactive,
		search: opts.search,
		page: pagination.page,
		per_page: pagination.perPage,
	});
	return internalJson<PaginatedResult<IngredientWithAllergens>>(
		`/api/ingredients/paginated${qs}`,
		caller,
	);
}

export async function createIngredient(
	data: InsertIngredient,
	caller: InternalCaller,
): Promise<Ingredient> {
	return ingredientConflictAware<Ingredient>('/api/ingredients', caller, {
		method: 'POST',
		body: JSON.stringify(normalizeBody(data as unknown as Record<string, unknown>)),
	});
}

export async function updateIngredient(
	id: string,
	data: UpdateIngredient,
	caller: InternalCaller,
): Promise<Ingredient | null> {
	// Preserve three-state cost_per_unit: present+value → set, present+null →
	// clear, absent → leave alone. `normalizeBody` strips `undefined` but lets
	// `null` through, which is exactly the semantic we want on the wire.
	const body: Record<string, unknown> = { ...(data as Record<string, unknown>) };
	if (!('cost_per_unit' in data)) delete body.cost_per_unit;

	try {
		return await internalJson<Ingredient>(`/api/ingredients/${id}`, caller, {
			method: 'PATCH',
			body: JSON.stringify(normalizeBody(body)),
		});
	} catch (err) {
		if (isInternalApiError(err) && err.status === 404) return null;
		if (isInternalApiError(err) && err.status === 409) {
			throw new ConflictError('An ingredient with this name already exists');
		}
		throw err;
	}
}

export async function deactivateIngredient(
	id: string,
	caller: InternalCaller,
): Promise<Ingredient | null> {
	return internalJsonOrNull<Ingredient>(`/api/ingredients/${id}/deactivate`, caller, {
		method: 'POST',
	});
}

export async function addIngredientAllergen(
	ingredientId: string,
	allergenId: string,
	caller: InternalCaller,
): Promise<void> {
	await internalJson<void>(
		`/api/ingredients/${ingredientId}/allergens/${allergenId}`,
		caller,
		{ method: 'POST' },
	);
}

export async function removeIngredientAllergen(
	ingredientId: string,
	allergenId: string,
	caller: InternalCaller,
): Promise<void> {
	await internalJson<void>(
		`/api/ingredients/${ingredientId}/allergens/${allergenId}`,
		caller,
		{ method: 'DELETE' },
	);
}

export async function setIngredientAllergens(
	ingredientId: string,
	allergenIds: string[],
	caller: InternalCaller,
): Promise<void> {
	await internalJson<void>(
		`/api/ingredients/${ingredientId}/allergens`,
		caller,
		{
			method: 'PUT',
			body: JSON.stringify({ allergen_ids: allergenIds }),
		},
	);
}
