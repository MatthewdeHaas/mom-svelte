// Validation for the admin manual-order form.

import { describe, it, expect } from 'vitest';
import { ManualOrderSchema, MAX_ORDER_QUANTITY } from '$lib/server/schemas/manual-order';

const COMPANY = '11111111-1111-4111-8111-111111111111';
const RECIPE = '22222222-2222-4222-8222-222222222222';

function base(overrides: Record<string, string> = {}) {
  return {
    company_id: COMPANY,
    recipe_id: RECIPE,
    serving_date: '2027-01-11',
    shipment_date: '2027-01-08',
    meal_category: 'Lunch',
    amount: '12',
    portion_size: '',
    day: '',
    client: '',
    storage: 'ambient',
    status: 'pending',
    quantity: '1',
    ...overrides,
  };
}

const fieldErrors = (input: Record<string, string>) => {
  const r = ManualOrderSchema.safeParse(input);
  if (r.success) return {};
  const out: Record<string, string> = {};
  for (const i of r.error.issues) out[String(i.path[0])] ??= i.message;
  return out;
};

describe('ManualOrderSchema', () => {
  it('accepts a minimal valid order and applies defaults', () => {
    const r = ManualOrderSchema.safeParse(base());
    expect(r.success).toBe(true);
    if (!r.success) return;
    expect(r.data.quantity).toBe(1);
    expect(r.data.status).toBe('pending');
    expect(r.data.portion_size).toBeNull();
    expect(r.data.day).toBeNull();
    expect(r.data.client).toBeNull();
    expect(r.data.frozen).toBe(false);
    expect(r.data.chilled).toBe(false);
  });

  it('maps storage onto the frozen / chilled flags', () => {
    const frozen = ManualOrderSchema.parse(base({ storage: 'frozen' }));
    expect([frozen.frozen, frozen.chilled]).toEqual([true, false]);
    const chilled = ManualOrderSchema.parse(base({ storage: 'chilled' }));
    expect([chilled.frozen, chilled.chilled]).toEqual([false, true]);
  });

  it('rejects a shipment date after the serving date', () => {
    expect(fieldErrors(base({ shipment_date: '2027-01-12' })).shipment_date).toMatch(/on or before/);
  });

  it('allows shipment on the same day as serving', () => {
    expect(fieldErrors(base({ shipment_date: '2027-01-11' }))).toEqual({});
  });

  it('requires a company and a recipe', () => {
    const e = fieldErrors(base({ company_id: '', recipe_id: '' }));
    expect(e.company_id).toBeDefined();
    expect(e.recipe_id).toBeDefined();
  });

  it('rejects zero or non-numeric amounts', () => {
    expect(fieldErrors(base({ amount: '0' })).amount).toBeDefined();
    expect(fieldErrors(base({ amount: 'lots' })).amount).toBeDefined();
  });

  it('treats a blank quantity as one order', () => {
    expect(ManualOrderSchema.parse(base({ quantity: '' })).quantity).toBe(1);
  });

  it('accepts quantities up to the cap and rejects beyond it', () => {
    expect(ManualOrderSchema.parse(base({ quantity: String(MAX_ORDER_QUANTITY) })).quantity).toBe(
      MAX_ORDER_QUANTITY,
    );
    expect(fieldErrors(base({ quantity: String(MAX_ORDER_QUANTITY + 1) })).quantity).toBeDefined();
  });

  it('rejects fractional and zero quantities', () => {
    expect(fieldErrors(base({ quantity: '2.5' })).quantity).toBeDefined();
    expect(fieldErrors(base({ quantity: '0' })).quantity).toBeDefined();
  });

  it('restricts day to 1..7 and portion size to positive values', () => {
    expect(fieldErrors(base({ day: '8' })).day).toBeDefined();
    expect(fieldErrors(base({ day: '3' }))).toEqual({});
    expect(fieldErrors(base({ portion_size: '-1' })).portion_size).toBeDefined();
  });
});
