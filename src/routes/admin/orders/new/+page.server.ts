import { fail, redirect } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createOrder, getCompanies, getRecipes } from '$lib/server/queries/_rust-dispatch';
import { callerFromLocals } from '$lib/server/api-client';
import { parseFormData } from '$lib/server/form';
import { ManualOrderSchema } from '$lib/server/schemas/manual-order';

export const load: PageServerLoad = async ({ locals }) => {
  const caller = callerFromLocals(locals);
  const [companies, recipes] = await Promise.all([
    getCompanies({ includeInactive: false }, caller),
    getRecipes({ includeInactive: false }, caller),
  ]);
  return {
    companies: companies.map((c) => ({ id: c.id, name: c.name })),
    recipes: recipes.map((r) => ({ id: r.id, name: r.name })),
  };
};

export const actions: Actions = {
  create: async ({ request, locals }) => {
    const form = await request.formData();
    const parsed = parseFormData(ManualOrderSchema, form);
    if (!parsed.success) {
      return fail(422, {
        action: 'create' as const,
        errors: parsed.errors,
        values: Object.fromEntries(form),
      });
    }

    const d = parsed.data;
    const caller = callerFromLocals(locals);
    try {
      await createOrder(
        {
          company_id: d.company_id,
          recipe_id: d.recipe_id,
          created_by: locals.user!.id,
          order_source: 'admin_manual',
          status: d.status,
          meal_category: d.meal_category,
          amount: d.amount,
          portion_size: d.portion_size,
          day: d.day,
          serving_date: d.serving_date,
          shipment_date: d.shipment_date,
          frozen: d.frozen,
          chilled: d.chilled,
          client: d.client,
        },
        caller,
      );
    } catch (err) {
      const message = err instanceof Error ? err.message : 'Unknown error';
      return fail(500, {
        action: 'create' as const,
        error: `Could not create the order: ${message}`,
        values: Object.fromEntries(form),
      });
    }

    redirect(303, '/admin/orders');
  },
};
