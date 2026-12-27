// Rust domain: crates/api/src/recipes.rs. Split out of the former _rust-dispatch.ts.

import type { InternalCaller } from '$lib/server/api-client';
import { ConflictError } from '$lib/server/errors';
import type { PaginatedResult, PaginationParams } from '../pagination';
import { internalJson, internalJsonOrNull, isInternalApiError, filtersToQueryString, normalizeBody, recipeConflictAware } from './shared';

// -------------------------------------------------------------------
// RECIPES — global master data (no company scoping).
//
// Rust owns these end-to-end: `require_admin` on every mutation, 403
// for clients. Reads are open to all authenticated callers. Wire
// shapes match TS types field-for-field. Conflicts translate
// `409 → ConflictError('A recipe with this name already exists')`
// on both create + update; 404 → null on id-scoped reads +
// idempotent soft-delete. `getRecipesWithIngredientsByIds` returns
// a Map keyed by id to preserve the SQL surface (Rust emits a flat
// Vec, we rebuild the Map client-side). The `addRecipeIngredient`
// / `removeRecipeIngredient` / `setRecipeIngredients` wrappers
// previously accepted a `PoolClient` to compose with outer
// transactions; no in-repo caller uses that capability, so the
// dispatcher drops it.
// -------------------------------------------------------------------

import type {
	Recipe,
	InsertRecipe,
	UpdateRecipe,
	RecipeWithIngredients,
	RecipeIngredient,
} from '$lib/types';

export async function getRecipes(
	opts: { includeInactive?: boolean } = {},
	caller: InternalCaller,
): Promise<Recipe[]> {
	const qs = filtersToQueryString({ include_inactive: opts.includeInactive });
	return internalJson<Recipe[]>(`/api/recipes${qs}`, caller);
}

export async function getRecipeById(
	id: string,
	opts: { includeInactive?: boolean } = {},
	caller: InternalCaller,
): Promise<Recipe | null> {
	const qs = filtersToQueryString({ include_inactive: opts.includeInactive });
	return internalJsonOrNull<Recipe>(`/api/recipes/${id}${qs}`, caller);
}

export async function getRecipeByName(
	name: string,
	opts: { includeInactive?: boolean } = {},
	caller: InternalCaller,
): Promise<Recipe | null> {
	const qs = filtersToQueryString({ name, include_inactive: opts.includeInactive });
	return internalJsonOrNull<Recipe>(`/api/recipes/by-name${qs}`, caller);
}

export async function getRecipeWithIngredients(
	id: string,
	opts: { includeInactive?: boolean } = {},
	caller: InternalCaller,
): Promise<RecipeWithIngredients | null> {
	const qs = filtersToQueryString({ include_inactive: opts.includeInactive });
	return internalJsonOrNull<RecipeWithIngredients>(
		`/api/recipes/${id}/with-ingredients${qs}`,
		caller,
	);
}

export async function getRecipesWithIngredients(
	opts: { includeInactive?: boolean } = {},
	caller: InternalCaller,
): Promise<RecipeWithIngredients[]> {
	const qs = filtersToQueryString({ include_inactive: opts.includeInactive });
	return internalJson<RecipeWithIngredients[]>(`/api/recipes/with-ingredients${qs}`, caller);
}

export async function getRecipesWithIngredientsByIds(
	ids: string[],
	caller: InternalCaller,
): Promise<Map<string, RecipeWithIngredients>> {
	if (ids.length === 0) return new Map();
	const qs = filtersToQueryString({ ids: ids.join(',') });
	const rows = await internalJson<RecipeWithIngredients[]>(`/api/recipes/by-ids${qs}`, caller);
	const map = new Map<string, RecipeWithIngredients>();
	for (const r of rows) map.set(r.id, r);
	return map;
}

export async function getRecipesWithIngredientsPaginated(
	opts: { includeInactive?: boolean; search?: string },
	pagination: PaginationParams,
	caller: InternalCaller,
): Promise<PaginatedResult<RecipeWithIngredients>> {
	const qs = filtersToQueryString({
		include_inactive: opts.includeInactive,
		search: opts.search,
		page: pagination.page,
		per_page: pagination.perPage,
	});
	return internalJson<PaginatedResult<RecipeWithIngredients>>(
		`/api/recipes/paginated${qs}`,
		caller,
	);
}

export async function getRecipeIngredients(
	recipeId: string,
	caller: InternalCaller,
): Promise<RecipeIngredient[]> {
	return internalJson<RecipeIngredient[]>(`/api/recipes/${recipeId}/ingredients`, caller);
}

export async function createRecipe(
	data: InsertRecipe,
	caller: InternalCaller,
): Promise<Recipe> {
	return recipeConflictAware<Recipe>('/api/recipes', caller, {
		method: 'POST',
		body: JSON.stringify(normalizeBody(data as unknown as Record<string, unknown>)),
	});
}

export async function updateRecipe(
	id: string,
	data: UpdateRecipe,
	caller: InternalCaller,
): Promise<Recipe | null> {
	// Three-state price_per_meal: present+value → set, present+null →
	// clear, absent → leave alone. `normalizeBody` strips `undefined`
	// but passes `null`, which is the semantic we want on the wire.
	const body: Record<string, unknown> = { ...(data as Record<string, unknown>) };
	if (!('price_per_meal' in data)) delete body.price_per_meal;

	try {
		return await internalJson<Recipe>(`/api/recipes/${id}`, caller, {
			method: 'PATCH',
			body: JSON.stringify(normalizeBody(body)),
		});
	} catch (err) {
		if (isInternalApiError(err) && err.status === 404) return null;
		if (isInternalApiError(err) && err.status === 409) {
			throw new ConflictError('A recipe with this name already exists');
		}
		throw err;
	}
}

export async function deactivateRecipe(
	id: string,
	caller: InternalCaller,
): Promise<Recipe | null> {
	return internalJsonOrNull<Recipe>(`/api/recipes/${id}/deactivate`, caller, {
		method: 'POST',
	});
}

export async function addRecipeIngredient(
	recipeId: string,
	ingredientId: string,
	amount: number,
	unit: string,
	caller: InternalCaller,
): Promise<void> {
	await internalJson<void>(
		`/api/recipes/${recipeId}/ingredients/${ingredientId}`,
		caller,
		{ method: 'POST', body: JSON.stringify({ amount, unit }) },
	);
}

export async function removeRecipeIngredient(
	recipeId: string,
	ingredientId: string,
	caller: InternalCaller,
): Promise<void> {
	await internalJson<void>(
		`/api/recipes/${recipeId}/ingredients/${ingredientId}`,
		caller,
		{ method: 'DELETE' },
	);
}

export async function setRecipeIngredients(
	recipeId: string,
	ingredient: Array<{ ingredient_id: string; amount: number; unit: string }>,
	caller: InternalCaller,
): Promise<void> {
	await internalJson<void>(`/api/recipes/${recipeId}/ingredients`, caller, {
		method: 'PUT',
		body: JSON.stringify({ ingredient }),
	});
}

export async function isRecipeActive(
	id: string,
	caller: InternalCaller,
): Promise<boolean> {
	const r = await internalJson<{ active: boolean }>(`/api/recipes/${id}/active`, caller);
	return r.active;
}
