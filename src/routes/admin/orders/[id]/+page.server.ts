import { fail, error } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import {
  getOrderById,
  updateOrder,
  setOrderStatus,
} from '$lib/server/queries/_rust-dispatch';
import type { OrderStatus } from '$lib/types';
import { callerFromLocals } from '$lib/server/api-client';
import { parseFormData } from '$lib/server/form';
import { UpdateOrderSchema } from '$lib/server/schemas/order';

export const load: PageServerLoad = async ({ params, locals }) => {
  const caller = callerFromLocals(locals);
  const order = await getOrderById(params.id, caller);
  if (!order) error(404, 'Order not found');
  return {
    order,
    breadcrumb: `${order.recipe?.name ?? 'Order'} · ${order.company.name}`,
  };
};

export const actions: Actions = {
  update: async ({ request, params, locals }) => {
    const form = await request.formData();
    const parsed = parseFormData(UpdateOrderSchema, form);

    if (!parsed.success) {
      return fail(422, {
        action: 'update',
        errors: parsed.errors,
        values: Object.fromEntries(form),
      });
    }

    const { amount, portion_size, day, meal_category, serving_date, shipment_date, frozen, chilled, client } = parsed.data;

    const caller = callerFromLocals(locals);
    await updateOrder(
      params.id,
      {
        amount,
        portion_size,
        day,
        meal_category,
        serving_date: new Date(serving_date),
        shipment_date: shipment_date ? new Date(shipment_date) : undefined,
        frozen,
        chilled,
        client,
      },
      caller,
    );

    return { action: 'update', success: true };
  },

  // Free-form: any status can be set from any state. Nothing is final.
  setStatus: async ({ params, request, locals }) => {
    const form = await request.formData();
    const target = form.get('target_status');
    const valid: OrderStatus[] = ['pending', 'confirmed', 'fulfilled', 'cancelled'];
    if (typeof target !== 'string' || !valid.includes(target as OrderStatus)) {
      return fail(400, { action: 'setStatus', error: 'Invalid status' });
    }

    const caller = callerFromLocals(locals);
    const order = await setOrderStatus(params.id, target as OrderStatus, caller);
    if (!order) error(404, 'Order not found');
    return { action: 'setStatus', success: true, status: target };
  },
};
