// Rust domain: crates/api/src/financials.rs. Split out of the former _rust-dispatch.ts.

import type { InternalCaller } from '$lib/server/api-client';
import type { PaginatedResult, PaginationParams } from '../pagination';
import { internalJson, internalJsonOrNull, filtersToQueryString } from './shared';

// -------------------------------------------------------------------
// FINANCIALS — admin-only recipe margins + invoice summaries.
//
// Every Rust handler hard-rejects client callers with 403. No scoping
// logic needed here. Wire shapes:
//  - `RecipeMargin` matches Rust `RecipeMarginRow` field-for-field;
//    numeric fields serialize as plain JSON numbers on both sides.
//  - `PaginatedResult<RecipeMargin>` uses `#[serde(rename_all =
//    "camelCase")]` on the Rust side → `{data,total,page,perPage,totalPages}`.
//  - `InvoiceSummary.line_items[].serving_date` arrives as a
//    `YYYY-MM-DD` string from Rust; the only consumer wraps every
//    value in `new Date(...)` which accepts both.
//  - `getInvoiceData` preserves 404-→ null via `internalJsonOrNull`.
// -------------------------------------------------------------------

export interface RecipeMargin {
	id: string;
	name: string;
	price_per_meal: number | null;
	ingredient_cost: number | null;
	margin: number | null;
	margin_pct: number | null;
}

export interface InvoiceLineItem {
	order_id: string;
	recipe_name: string;
	serving_date: Date | string;
	amount: number;
	unit_price: number;
	line_total: number;
}

export interface InvoiceSummary {
	company_id: string;
	company_name: string;
	shipping_address: string | null;
	line_items: InvoiceLineItem[];
	subtotal: number;
}

export async function getRecipesWithMarginsPaginated(
	pagination: PaginationParams,
	caller: InternalCaller,
): Promise<PaginatedResult<RecipeMargin>> {
	const qs = filtersToQueryString({
		page: pagination.page,
		per_page: pagination.perPage,
	});
	return internalJson<PaginatedResult<RecipeMargin>>(
		`/api/financials/recipe-margins/paginated${qs}`,
		caller,
	);
}

export async function getInvoiceData(
	companyId: string,
	from: string,
	to: string,
	caller: InternalCaller,
): Promise<InvoiceSummary | null> {
	const qs = filtersToQueryString({ company_id: companyId, from, to });
	return internalJsonOrNull<InvoiceSummary>(`/api/financials/invoice${qs}`, caller);
}
