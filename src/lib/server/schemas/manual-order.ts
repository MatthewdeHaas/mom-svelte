import { z } from 'zod';

/** Upper bound on identical orders created by one submit. */
export const MAX_ORDER_QUANTITY = 50;

const isoDate = z.string().regex(/^\d{4}-\d{2}-\d{2}$/, 'Pick a valid date');

/** Optional numeric form field: blank becomes null, anything else must parse. */
const optionalNumber = (label: string, opts: { int?: boolean; min?: number; max?: number } = {}) =>
  z
    .string()
    .optional()
    .transform((v) => {
      const t = (v ?? '').trim();
      return t === '' ? null : Number(t);
    })
    .refine(
      (v) =>
        v === null ||
        (Number.isFinite(v) &&
          (!opts.int || Number.isInteger(v)) &&
          (opts.min === undefined || v >= opts.min) &&
          (opts.max === undefined || v <= opts.max)),
      { message: `${label} is out of range` },
    );

/**
 * Manual admin order. `quantity` creates that many identical orders for the
 * chosen company, which is how one submit covers several deliveries of the
 * same meal.
 */
export const ManualOrderSchema = z
  .object({
    company_id: z.string().uuid('Choose a company'),
    recipe_id: z.string().uuid('Choose a recipe'),
    serving_date: isoDate,
    shipment_date: isoDate,
    meal_category: z.string().transform((v) => v.trim()).pipe(z.string().min(1, 'Meal category is required')),
    amount: z.coerce.number({ error: 'Amount must be a number' }).gt(0, 'Amount must be greater than 0'),
    portion_size: optionalNumber('Portion size', { min: 0 }).refine(
      (v) => v === null || v > 0,
      { message: 'Portion size must be positive' },
    ),
    day: optionalNumber('Day', { int: true, min: 1, max: 7 }),
    client: z
      .string()
      .optional()
      .transform((v) => (v ?? '').trim() || null),
    storage: z.enum(['ambient', 'chilled', 'frozen']).default('ambient'),
    status: z.enum(['pending', 'confirmed']).default('pending'),
    quantity: z
      .string()
      .optional()
      .transform((v) => {
        const t = (v ?? '').trim();
        return t === '' ? 1 : Number(t);
      })
      .pipe(
        z
          .number({ error: 'Number of orders must be a whole number' })
          .int('Number of orders must be a whole number')
          .min(1, 'At least one order is required')
          .max(MAX_ORDER_QUANTITY, `Create at most ${MAX_ORDER_QUANTITY} orders at once`),
      ),
  })
  .superRefine((d, ctx) => {
    if (d.shipment_date > d.serving_date) {
      ctx.addIssue({
        code: 'custom',
        path: ['shipment_date'],
        message: 'Shipment date must be on or before serving date',
      });
    }
  })
  .transform((d) => ({
    ...d,
    frozen: d.storage === 'frozen',
    chilled: d.storage === 'chilled',
  }));

export type ManualOrderInput = z.output<typeof ManualOrderSchema>;
