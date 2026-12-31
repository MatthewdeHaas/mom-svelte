import { fail } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import {
  getCompanies,
  getOrders,
  getOrdersPaginated,
  setOrdersActiveBatch,
  setOrdersStatusBatch,
  type OrderFilters,
} from '$lib/server/queries/_rust-dispatch';
import { callerFromLocals } from '$lib/server/api-client';
import { parsePaginationParams } from '$lib/server/queries/pagination';
import { parseOrderFilters, type OrderListFilters } from '$lib/utils/order-filters';
import { weekBoundsEST, todayEST } from '$lib/utils/dates';
import type { OrderStatus } from '$lib/types';

/** Map UI filter state to the Rust `OrderFilters` wire shape. Blank values are omitted. */
function toApiFilters(f: OrderListFilters): OrderFilters {
  const out: OrderFilters = {};
  const q = f.q.trim();
  if (q) out.q = q;
  if (f.statuses.length) out.statuses = f.statuses.join(',');
  if (f.company_ids.length) out.company_ids = f.company_ids.join(',');
  if (f.order_sources.length) out.order_sources = f.order_sources.join(',');
  if (f.serving_from) out.serving_date_from = f.serving_from;
  if (f.serving_to) out.serving_date_to = f.serving_to;
  if (f.shipment_from) out.shipment_date_from = f.shipment_from;
  if (f.shipment_to) out.shipment_date_to = f.shipment_to;
  if (f.frozen) out.frozen = f.frozen === 'true';
  if (f.chilled) out.chilled = f.chilled === 'true';
  if (f.include_inactive) out.include_inactive = true;
  return out;
}

/** The serving week "Confirm all" targets: the serving filter if set, otherwise this week. */
function targetWeek(f: OrderListFilters): { from: string; to: string } {
  if (f.serving_from && f.serving_to) return { from: f.serving_from, to: f.serving_to };
  return weekBoundsEST(todayEST());
}

/**
 * Narrow the page's filters to the pending, active orders in the target
 * week. Shared by the button count and the action so they always agree.
 */
function confirmWeekScope(f: OrderListFilters): OrderListFilters {
  const week = targetWeek(f);
  return {
    ...f,
    statuses: ['pending'],
    include_inactive: false,
    serving_from: week.from,
    serving_to: week.to,
  };
}

export const load: PageServerLoad = async ({ url, locals }) => {
  const caller = callerFromLocals(locals);
  const f = parseOrderFilters(url.searchParams);
  const pagination = parsePaginationParams(url);
  const week = targetWeek(f);

  const [ordersResult, companies, weekPending] = await Promise.all([
    getOrdersPaginated(toApiFilters(f), pagination, caller),
    getCompanies({ includeInactive: false }, caller),
    // Only the total is used: how many orders "Confirm all" would touch.
    getOrdersPaginated(toApiFilters(confirmWeekScope(f)), { page: 1, perPage: 1 }, caller),
  ]);

  return {
    orders: ordersResult.data,
    pagination: {
      page: ordersResult.page,
      perPage: ordersResult.perPage,
      total: ordersResult.total,
      totalPages: ordersResult.totalPages,
    },
    companies,
    filters: f,
    week,
    weekPendingCount: weekPending.total,
  };
};

export const actions: Actions = {
  bulkStatus: async ({ request, locals }) => {
    const form = await request.formData();
    const ids = form.getAll('order_id') as string[];
    const target = form.get('target_status') as string;

    if (ids.length === 0) {
      return fail(400, { action: 'bulkStatus', error: 'No orders selected' });
    }

    const validStatuses: OrderStatus[] = ['pending', 'confirmed', 'fulfilled', 'cancelled'];
    if (!validStatuses.includes(target as OrderStatus)) {
      return fail(400, { action: 'bulkStatus', error: 'Invalid target status' });
    }

    const caller = callerFromLocals(locals);
    const updated = await setOrdersStatusBatch(ids, target as OrderStatus, caller);
    return { action: 'bulkStatus', success: true, count: updated.length, target };
  },

  /** Soft delete (`active=false`) or restore (`active=true`) the selected orders. */
  bulkActive: async ({ request, locals }) => {
    const form = await request.formData();
    const ids = form.getAll('order_id') as string[];
    const active = form.get('active') === 'true';

    if (ids.length === 0) {
      return fail(400, { action: 'bulkActive', error: 'No orders selected' });
    }

    const caller = callerFromLocals(locals);
    const changed = await setOrdersActiveBatch(ids, active, caller);
    return { action: 'bulkActive', success: true, count: changed.length, active };
  },

  /**
   * Confirm every pending order in the target week. The form posts the
   * page's query string so the other filters (company, source, search…)
   * still narrow the set, matching what the table shows.
   */
  confirmWeek: async ({ request, locals }) => {
    const form = await request.formData();
    const f = parseOrderFilters(new URLSearchParams(String(form.get('filters') ?? '')));
    const caller = callerFromLocals(locals);

    const pending = await getOrders(toApiFilters(confirmWeekScope(f)), caller);
    if (pending.length === 0) {
      return { action: 'bulkStatus', success: true, count: 0, target: 'confirmed' };
    }
    const updated = await setOrdersStatusBatch(
      pending.map((o) => o.id),
      'confirmed',
      caller,
    );
    return { action: 'bulkStatus', success: true, count: updated.length, target: 'confirmed' };
  },
};
