// Rust domain: crates/api/src/menus.rs. Split out of the former _rust-dispatch.ts.

import type { InternalCaller } from '$lib/server/api-client';
import type {
	DayOfWeek,
	InsertMenu,
	InsertMenuRecipe,
	Menu,
	MenuRecipe,
	MenuRecipeWithName,
	MenuWithRecipes,
	UpdateMenu,
} from '$lib/types';
import { internalJson, internalJsonOrNull, isInternalApiError, filtersToQueryString, normalizeBody, isoToDate } from './shared';

// -----
// menus — GLOBAL master data (no company scoping). Admin writes, both
// roles read. The Rust service 403s client callers on any mutation.
//
// Wire-shape note: `start_date` / `end_date` on `Menu` are `Date | null`
// in the TS surface (pg `DATE` → `Date`), but Rust emits ISO strings or
// `null`. Rehydrate on every return so route code that calls
// `new Date(m.start_date!) <= d` keeps working.
// -----

/** Rehydrate `start_date` / `end_date` on a single menu row. */
function hydrateMenu<T extends { start_date: unknown; end_date: unknown }>(row: T): T {
	return {
		...row,
		start_date: row.start_date == null ? null : isoToDate(row.start_date),
		end_date: row.end_date == null ? null : isoToDate(row.end_date),
	};
}

/** Rehydrate dates on a menu-with-recipes payload (menu-level only; recipe slots carry no dates). */
function hydrateMenuWithRecipes(m: MenuWithRecipes): MenuWithRecipes {
	return hydrateMenu(m);
}

/** GET /api/menus — ordered `name ASC` on the server. */
export async function getMenus(
	opts: { includeInactive?: boolean } = {},
	caller: InternalCaller
): Promise<Menu[]> {
	const qs = filtersToQueryString({ include_inactive: opts.includeInactive });
	const rows = await internalJson<Menu[]>(`/api/menus${qs}`, caller);
	return rows.map(hydrateMenu);
}

/** GET /api/menus/:id — 404 → null. */
export async function getMenuById(
	id: string,
	opts: { includeInactive?: boolean } = {},
	caller: InternalCaller
): Promise<Menu | null> {
	const qs = filtersToQueryString({ include_inactive: opts.includeInactive });
	const row = await internalJsonOrNull<Menu>(`/api/menus/${id}${qs}`, caller);
	return row == null ? null : hydrateMenu(row);
}

/** GET /api/menus/:id/with-recipes — 404 → null. */
export async function getMenuWithRecipes(
	id: string,
	caller: InternalCaller
): Promise<MenuWithRecipes | null> {
	const row = await internalJsonOrNull<MenuWithRecipes>(
		`/api/menus/${id}/with-recipes`,
		caller
	);
	return row == null ? null : hydrateMenuWithRecipes(row);
}

/** GET /api/menus/with-recipes — list of all active menus with embedded recipe slots. */
export async function getMenusWithRecipes(
	opts: { includeInactive?: boolean } = {},
	caller: InternalCaller
): Promise<MenuWithRecipes[]> {
	const qs = filtersToQueryString({ include_inactive: opts.includeInactive });
	const rows = await internalJson<MenuWithRecipes[]>(`/api/menus/with-recipes${qs}`, caller);
	return rows.map(hydrateMenuWithRecipes);
}

/** GET /api/menus/:id/recipes — slot list w/ embedded `recipe_name`. */
export async function getMenuRecipes(
	menuId: string,
	caller: InternalCaller
): Promise<MenuRecipeWithName[]> {
	return internalJson<MenuRecipeWithName[]>(`/api/menus/${menuId}/recipes`, caller);
}

/**
 * GET /api/menus/active-for-date?date=YYYY-MM-DD — the active menu
 * covering a given calendar date, or `null`. Mirrors the SQL path's
 * "most-recent start_date wins" tiebreaker on the server.
 */
export async function getActiveMenuForDate(
	date: Date,
	caller: InternalCaller
): Promise<Menu | null> {
	const qs = filtersToQueryString({ date });
	const row = await internalJsonOrNull<Menu>(`/api/menus/active-for-date${qs}`, caller);
	return row == null ? null : hydrateMenu(row);
}

/**
 * GET /api/menus/:id/slot — single slot lookup by composite key. The TS
 * path returned `MenuRecipe | null`; preserve that via `internalJsonOrNull`.
 */
export async function getMenuSlot(
	menuId: string,
	cycleWeek: 1 | 2 | 3 | 4,
	dayOfWeek: DayOfWeek,
	mealCategory: string,
	caller: InternalCaller
): Promise<MenuRecipe | null> {
	const qs = filtersToQueryString({
		cycle_week: cycleWeek,
		day_of_week: dayOfWeek,
		meal_category: mealCategory,
	});
	return internalJsonOrNull<MenuRecipe>(`/api/menus/${menuId}/slot${qs}`, caller);
}

/** POST /api/menus — admin-only; 403 for clients. Rehydrates returned dates. */
export async function createMenu(
	data: InsertMenu,
	caller: InternalCaller
): Promise<Menu> {
	const row = await internalJson<Menu>('/api/menus', caller, {
		method: 'POST',
		body: JSON.stringify(normalizeBody(data as unknown as Record<string, unknown>))
	});
	return hydrateMenu(row);
}

/** PATCH /api/menus/:id — 404 → null. Rehydrates returned dates. */
export async function updateMenu(
	id: string,
	data: UpdateMenu,
	caller: InternalCaller
): Promise<Menu | null> {
	const row = await internalJsonOrNull<Menu>(`/api/menus/${id}`, caller, {
		method: 'PATCH',
		body: JSON.stringify(normalizeBody(data as unknown as Record<string, unknown>))
	});
	return row == null ? null : hydrateMenu(row);
}

/** POST /api/menus/:id/deactivate — soft delete; 404 → null. */
export async function deactivateMenu(
	id: string,
	caller: InternalCaller
): Promise<Menu | null> {
	const row = await internalJsonOrNull<Menu>(`/api/menus/${id}/deactivate`, caller, {
		method: 'POST',
	});
	return row == null ? null : hydrateMenu(row);
}

/**
 * PUT /api/menus/:id/slot — upsert on the composite key
 * `(menu_id, cycle_week, day_of_week, meal_category)`. Server handles
 * the ON CONFLICT.
 */
export async function setMenuSlot(
	data: InsertMenuRecipe,
	caller: InternalCaller
): Promise<MenuRecipe> {
	return internalJson<MenuRecipe>(`/api/menus/${data.menu_id}/slot`, caller, {
		method: 'PUT',
		body: JSON.stringify(normalizeBody(data as unknown as Record<string, unknown>))
	});
}

/**
 * DELETE /api/menus/:id/slot — clears a single slot by composite key.
 * TS path returned void regardless of row-count; Rust 404 is swallowed.
 */
export async function clearMenuSlot(
	menuId: string,
	cycleWeek: 1 | 2 | 3 | 4,
	dayOfWeek: DayOfWeek,
	mealCategory: string,
	caller: InternalCaller
): Promise<void> {
	const qs = filtersToQueryString({
		cycle_week: cycleWeek,
		day_of_week: dayOfWeek,
		meal_category: mealCategory,
	});
	try {
		await internalJson<void>(`/api/menus/${menuId}/slot${qs}`, caller, {
			method: 'DELETE',
		});
	} catch (err) {
		if (isInternalApiError(err) && err.status === 404) return;
		throw err;
	}
}

/**
 * PUT /api/menus/:id/slots — bulk replace of all slots for a menu.
 * Server transactionally wipes + inserts the new set.
 */
export async function setAllMenuSlots(
	menuId: string,
	slots: InsertMenuRecipe[],
	caller: InternalCaller
): Promise<void> {
	await internalJson<void>(`/api/menus/${menuId}/slots`, caller, {
		method: 'PUT',
		body: JSON.stringify({
			slots: slots.map((s) => normalizeBody(s as unknown as Record<string, unknown>)),
		}),
	});
}
