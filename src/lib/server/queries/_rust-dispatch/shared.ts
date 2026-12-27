// Domain query dispatcher for the Rust backend.
//
// Every exported function in this file forwards directly to the Rust
// service via `internalFetch` using a required `InternalCaller`.
// There is no local SQL fallback.

// NOTE: api-client.ts imports `$env/dynamic/private` at module load, which
// vitest can't resolve (its config only aliases `$lib`). To keep the test
// loader happy, we type-only import the types and lazy-load the runtime
// module inside the functions that actually hit the wire.

import type { InternalCaller } from '$lib/server/api-client';
import { ConflictError } from '$lib/server/errors';

type ApiClient = typeof import('$lib/server/api-client');
let _apiClient: ApiClient | undefined;
async function apiClient(): Promise<ApiClient> {
	if (!_apiClient) _apiClient = await import('$lib/server/api-client');
	return _apiClient;
}

// Lazy logger too — `$lib/server/logger` imports `$app/environment`, which
// vitest can't resolve. Loading it on demand keeps the test loader happy.
type Logger = (typeof import('$lib/server/logger'))['default'];
let _logger: Logger | undefined;
async function logger(): Promise<Logger> {
	if (!_logger) _logger = (await import('$lib/server/logger')).default;
	return _logger;
}

/** Lazy proxy for `internalFetch`. Dispatchers in sibling files import this. */
export async function internalFetch(
	...args: Parameters<ApiClient['internalFetch']>
): ReturnType<ApiClient['internalFetch']> {
	const m = await apiClient();
	return m.internalFetch(...args);
}

/** Lazy proxy for `internalJson<T>`. */
export async function internalJson<T>(
	...args: Parameters<ApiClient['internalJson']>
): Promise<T> {
	const m = await apiClient();
	return m.internalJson<T>(...args);
}

/**
 * Narrow `unknown` to the api-client's `InternalApiError`. We can't re-export
 * the class directly without re-triggering the `$env` import, so dispatchers
 * use this predicate instead of `err instanceof InternalApiError`.
 */
export function isInternalApiError(err: unknown): err is Error & { status: number; body: unknown } {
	return (
		typeof err === 'object' &&
		err !== null &&
		(err as { name?: string }).name === 'InternalApiError' &&
		typeof (err as { status?: unknown }).status === 'number'
	);
}

/**
 * Serialize a filter object into `[string, string][]` ready for
 * `URLSearchParams`. Drops undefined/null; converts `Date` to
 * ISO-date (`YYYY-MM-DD`) since every date filter the orders surface
 * accepts is a date-only value. Booleans become `"true"`/`"false"`.
 *
 * Exported so dispatchers in sibling query files can reuse it without
 * reimplementing the shuffling.
 */
export function serializeFilters(
	filters: Record<string, unknown>
): [string, string][] {
	const out: [string, string][] = [];
	for (const [k, v] of Object.entries(filters)) {
		if (v === undefined || v === null) continue;
		if (v instanceof Date) {
			// Pin to UTC-aware ISO date — matches the pg driver's
			// behavior for `::date` casts and keeps the Rust NaiveDate
			// parser happy.
			const yyyy = v.getUTCFullYear().toString().padStart(4, '0');
			const mm = (v.getUTCMonth() + 1).toString().padStart(2, '0');
			const dd = v.getUTCDate().toString().padStart(2, '0');
			out.push([k, `${yyyy}-${mm}-${dd}`]);
		} else if (typeof v === 'boolean') {
			out.push([k, v ? 'true' : 'false']);
		} else {
			out.push([k, String(v)]);
		}
	}
	return out;
}

/**
 * Build a query string from a filter object. Returns the leading `?`
 * only when at least one param is present.
 */
export function filtersToQueryString(filters: Record<string, unknown>): string {
	const pairs = serializeFilters(filters);
	if (pairs.length === 0) return '';
	const sp = new URLSearchParams();
	for (const [k, v] of pairs) sp.append(k, v);
	return `?${sp.toString()}`;
}

/**
 * Normalize a `Date` field in a POST/PATCH body down to a wire-safe
 * `YYYY-MM-DD` string. Non-Date values pass through. Idempotent for
 * strings and `null`.
 */
export function dateToIso(v: unknown): unknown {
	if (v instanceof Date) {
		const yyyy = v.getUTCFullYear().toString().padStart(4, '0');
		const mm = (v.getUTCMonth() + 1).toString().padStart(2, '0');
		const dd = v.getUTCDate().toString().padStart(2, '0');
		return `${yyyy}-${mm}-${dd}`;
	}
	return v;
}

/**
 * Clone + normalize every Date field in a body object (shallow). Also
 * drops `undefined` so JSON doesn't carry invalid trailing commas.
 */
export function normalizeBody<T extends Record<string, unknown>>(body: T): Record<string, unknown> {
	const out: Record<string, unknown> = {};
	for (const [k, v] of Object.entries(body)) {
		if (v === undefined) continue;
		out[k] = dateToIso(v);
	}
	return out;
}

// -------------------------------------------------------------------
// Shared result-shape helpers
// -------------------------------------------------------------------

/**
 * 404-aware wrapper. The deleted TS SQL path returned `null` on miss
 * for row-lookup functions (`getFooById`, etc.); the Rust service
 * returns 404. Translate so wrappers stay behaviourally identical.
 */
export async function internalJsonOrNull<T>(
	path: string,
	caller: InternalCaller,
	opts?: InternalFetchOptions
): Promise<T | null> {
	try {
		return await internalJson<T>(path, caller, opts);
	} catch (err) {
		if (isInternalApiError(err) && err.status === 404) return null;
		throw err;
	}
}

// Re-import the options type via a type-only path so we don't pull
// $env/dynamic/private into vitest's loader. Mirrors the lazy-proxy
// pattern above for runtime symbols.
export type InternalFetchOptions = import('$lib/server/api-client').InternalFetchOptions;

/**
 * Per-domain conflict-aware wrapper. Translates the Rust service's
 * 409 Conflict response into the SQL-path's `ConflictError` so route
 * `instanceof ConflictError` catches work verbatim. Four domains need
 * this (companies, recipes, ingredients, allergens) — each gets its
 * own helper to preserve the exact SQL-path message, since the Rust
 * side's message text differs per table.
 */
export async function companyConflictAware<T>(
	path: string,
	caller: InternalCaller,
	opts?: InternalFetchOptions
): Promise<T> {
	try {
		return await internalJson<T>(path, caller, opts);
	} catch (err) {
		if (isInternalApiError(err) && err.status === 409) {
			throw new ConflictError('A company with this name already exists');
		}
		throw err;
	}
}

export async function recipeConflictAware<T>(
	path: string,
	caller: InternalCaller,
	opts?: InternalFetchOptions
): Promise<T> {
	try {
		return await internalJson<T>(path, caller, opts);
	} catch (err) {
		if (isInternalApiError(err) && err.status === 409) {
			throw new ConflictError('A recipe with this name already exists');
		}
		throw err;
	}
}

export async function ingredientConflictAware<T>(
	path: string,
	caller: InternalCaller,
	opts?: InternalFetchOptions
): Promise<T> {
	try {
		return await internalJson<T>(path, caller, opts);
	} catch (err) {
		if (isInternalApiError(err) && err.status === 409) {
			throw new ConflictError('An ingredient with this name already exists');
		}
		throw err;
	}
}

export async function allergenConflictAware<T>(
	path: string,
	caller: InternalCaller,
	opts?: InternalFetchOptions
): Promise<T> {
	try {
		return await internalJson<T>(path, caller, opts);
	} catch (err) {
		if (isInternalApiError(err) && err.status === 409) {
			throw new ConflictError('An allergen with this name already exists');
		}
		throw err;
	}
}

/** Narrow a wire string (`YYYY-MM-DD`) back to a `Date`. */
export function isoToDate(iso: unknown): Date {
	if (iso instanceof Date) return iso;
	// `new Date("YYYY-MM-DD")` parses as UTC midnight — exactly what the
	// pg driver produces for a `DATE` column.
	return new Date(iso as string);
}

// -------------------------------------------------------------------
// Re-exports — type-only; the runtime symbols `internalFetch` /
// `internalJson` are the lazy proxies declared above.
// -------------------------------------------------------------------

export type { InternalCaller };
