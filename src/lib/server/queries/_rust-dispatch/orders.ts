// Rust domain: crates/api/src/orders.rs. Split out of the former _rust-dispatch.ts.

import type { InternalCaller } from '$lib/server/api-client';
import type {
	InsertOrder,
	Order,
	OrderDetail,
	OrderSource,
	OrderStatus,
	OrderSummary,
	UpdateOrder,
} from '$lib/types';
import type { PaginatedResult, PaginationParams } from '../pagination';
import { internalJson, internalJsonOrNull, filtersToQueryString, normalizeBody, isoToDate } from './shared';

// -----
// orders — admin + client surface. The Rust handlers enforce the
// client scoping (404 on cross-company read for clients; admin
// unrestricted). Wire shapes for `OrderSummary` / `OrderDetail`
// match the Rust `OrderSummaryRow` / `OrderDetailRow` field for
// field except that date columns are ISO strings over JSON — we
// rehydrate `serving_date` / `shipment_date` / `created_at` back to
// `Date` so routes that already do `instanceof Date` or `.getTime()`
// against the TS-path contract keep working.
// -----

export interface OrderFilters {
	company_id?: string;
	recipe_id?: string;
	status?: OrderStatus;
	order_source?: OrderSource;
	/** Comma-separated, e.g. `pending,confirmed`. Blank/absent = no filter. */
	statuses?: string;
	order_sources?: string;
	/** Comma-separated company ids. */
	company_ids?: string;
	serving_date_from?: string | Date;
	serving_date_to?: string | Date;
	shipment_date?: string | Date;
	shipment_date_from?: string | Date;
	shipment_date_to?: string | Date;
	frozen?: boolean;
	chilled?: boolean;
	/** Free-text match over company, recipe, client and meal category. */
	q?: string;
	/** Deactivated orders are hidden unless this is true. */
	include_inactive?: boolean;
}

function hydrateOrder<T extends { serving_date: unknown; shipment_date: unknown; created_at: unknown }>(
	row: T,
): T {
	return {
		...row,
		serving_date: isoToDate(row.serving_date),
		shipment_date: isoToDate(row.shipment_date),
		created_at: isoToDate(row.created_at),
	};
}

function hydrateOrderDetail(row: OrderDetail): OrderDetail {
	const base = hydrateOrder(row);
	return {
		...base,
		company: {
			...row.company,
			created_at: isoToDate(row.company.created_at),
		},
		recipe: row.recipe
			? { ...row.recipe, created_at: isoToDate(row.recipe.created_at) }
			: null,
	};
}

/** GET /api/orders — ordered server-side; filters serialize as query params. */
export async function getOrders(
	filters: OrderFilters = {},
	caller: InternalCaller,
): Promise<OrderSummary[]> {
	const qs = filtersToQueryString(filters as Record<string, unknown>);
	const rows = await internalJson<OrderSummary[]>(`/api/orders${qs}`, caller);
	return rows.map((r) => hydrateOrder(r));
}

/** GET /api/orders/paginated — same filter shape plus `page` + `per_page`. */
export async function getOrdersPaginated(
	filters: OrderFilters = {},
	pagination: PaginationParams,
	caller: InternalCaller,
): Promise<PaginatedResult<OrderSummary>> {
	const qs = filtersToQueryString({
		...(filters as Record<string, unknown>),
		page: pagination.page,
		per_page: pagination.perPage,
	});
	const page = await internalJson<PaginatedResult<OrderSummary>>(
		`/api/orders/paginated${qs}`,
		caller,
	);
	return { ...page, data: page.data.map((r) => hydrateOrder(r)) };
}

/** GET /api/orders/:id — 404 → null. */
export async function getOrderById(
	id: string,
	caller: InternalCaller,
): Promise<OrderDetail | null> {
	const row = await internalJsonOrNull<OrderDetail>(`/api/orders/${id}`, caller);
	return row ? hydrateOrderDetail(row) : null;
}

/** Convenience over `getOrders` — orders going out on a specific shipment date. */
export async function getOrdersByShipmentDate(
	shipmentDate: Date,
	caller: InternalCaller,
): Promise<OrderSummary[]> {
	return getOrders({ shipment_date: shipmentDate }, caller);
}

/** GET /api/orders/counts — status→count map, backfill missing statuses with 0. */
export async function getOrderCountsByStatus(
	filters: Pick<OrderFilters, 'serving_date_from' | 'serving_date_to'> = {},
	caller: InternalCaller,
): Promise<Record<OrderStatus, number>> {
	const qs = filtersToQueryString(filters as Record<string, unknown>);
	const raw = await internalJson<Partial<Record<OrderStatus, number>>>(
		`/api/orders/counts${qs}`,
		caller,
	);
	return {
		pending: raw.pending ?? 0,
		confirmed: raw.confirmed ?? 0,
		fulfilled: raw.fulfilled ?? 0,
		cancelled: raw.cancelled ?? 0,
	};
}

/** POST /api/orders — admin + client create. */
export async function createOrder(
	data: InsertOrder,
	caller: InternalCaller,
): Promise<Order> {
	const row = await internalJson<Order>('/api/orders', caller, {
		method: 'POST',
		body: JSON.stringify(normalizeBody(data as unknown as Record<string, unknown>)),
	});
	return hydrateOrder(row);
}

/** PATCH /api/orders/:id — 404 → null (preserve SQL-path contract). */
export async function updateOrder(
	id: string,
	data: UpdateOrder,
	caller: InternalCaller,
): Promise<Order | null> {
	const row = await internalJsonOrNull<Order>(`/api/orders/${id}`, caller, {
		method: 'PATCH',
		body: JSON.stringify(normalizeBody(data as unknown as Record<string, unknown>)),
	});
	return row ? hydrateOrder(row) : null;
}

/**
 * POST /api/orders/:id/confirm — pending → confirmed. 404 (or non-pending)
 * → null, matching the SQL `WHERE status = 'pending'` row-count semantics.
 */
export async function confirmOrder(
	id: string,
	caller: InternalCaller,
): Promise<Order | null> {
	const row = await internalJsonOrNull<Order>(`/api/orders/${id}/confirm`, caller, {
		method: 'POST',
	});
	return row ? hydrateOrder(row) : null;
}

/** POST /api/orders/:id/fulfill — confirmed → fulfilled; 404 → null. */
export async function fulfillOrder(
	id: string,
	caller: InternalCaller,
): Promise<Order | null> {
	const row = await internalJsonOrNull<Order>(`/api/orders/${id}/fulfill`, caller, {
		method: 'POST',
	});
	return row ? hydrateOrder(row) : null;
}

/** POST /api/orders/:id/cancel — pending|confirmed → cancelled; 404 → null. */
export async function cancelOrder(
	id: string,
	caller: InternalCaller,
): Promise<Order | null> {
	const row = await internalJsonOrNull<Order>(`/api/orders/${id}/cancel`, caller, {
		method: 'POST',
	});
	return row ? hydrateOrder(row) : null;
}

/**
 * POST /api/orders/batch/active — soft delete (`active: false`) or restore
 * (`active: true`). Returns the ids whose flag actually changed.
 */
export async function setOrdersActiveBatch(
	ids: string[],
	active: boolean,
	caller: InternalCaller,
): Promise<string[]> {
	if (ids.length === 0) return [];
	return internalJson<string[]>('/api/orders/batch/active', caller, {
		method: 'POST',
		body: JSON.stringify({ ids, active }),
	});
}

/**
 * POST /api/orders/batch/status — unconditional set over an id list.
 * Short-circuit on empty input to avoid a wasted roundtrip (and match
 * the TS-path early-return exactly).
 */
/** Free-form admin status set: any status from any state. */
export async function setOrderStatus(
	id: string,
	status: OrderStatus,
	caller: InternalCaller,
): Promise<Order | null> {
	const row = await internalJsonOrNull<Order>(`/api/orders/${id}/status`, caller, {
		method: 'POST',
		body: JSON.stringify({ status }),
	});
	return row ? hydrateOrder(row) : null;
}

export async function setOrdersStatusBatch(
	ids: string[],
	status: OrderStatus,
	caller: InternalCaller,
): Promise<Order[]> {
	if (ids.length === 0) return [];
	const rows = await internalJson<Order[]>('/api/orders/batch/status', caller, {
		method: 'POST',
		body: JSON.stringify({ ids, status }),
	});
	return rows.map((r) => hydrateOrder(r));
}
