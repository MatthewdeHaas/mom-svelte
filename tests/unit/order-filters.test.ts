// URL <-> filter-state round trip for the admin orders page. The URL is the
// source of truth, so these pin the wire format the loader and page share.

import { describe, it, expect } from 'vitest';
import {
  emptyOrderFilters,
  hasOrderFilters,
  orderFiltersToSearchParams,
  parseOrderFilters,
} from '$lib/utils/order-filters';

describe('order filters', () => {
  it('empty URL yields the default "all" state with no active filters', () => {
    const f = parseOrderFilters(new URLSearchParams(''));
    expect(f).toEqual(emptyOrderFilters());
    expect(f.include_inactive).toBe(false);
    expect(hasOrderFilters(f)).toBe(false);
  });

  it('multi-select values round trip as comma lists', () => {
    const sp = new URLSearchParams('statuses=pending,confirmed&company_ids=a,b&order_sources=client_portal');
    const f = parseOrderFilters(sp);
    expect(f.statuses).toEqual(['pending', 'confirmed']);
    expect(f.company_ids).toEqual(['a', 'b']);
    expect(f.order_sources).toEqual(['client_portal']);
    expect(orderFiltersToSearchParams(f).toString()).toBe(
      'statuses=pending%2Cconfirmed&company_ids=a%2Cb&order_sources=client_portal',
    );
  });

  it('reads legacy single-value params from old links', () => {
    const f = parseOrderFilters(new URLSearchParams('status=fulfilled&company_id=abc&order_source=excel_import'));
    expect(f.statuses).toEqual(['fulfilled']);
    expect(f.company_ids).toEqual(['abc']);
    expect(f.order_sources).toEqual(['excel_import']);
  });

  it('ignores blank list items and invalid tri-state values', () => {
    const f = parseOrderFilters(new URLSearchParams('statuses=,pending,&frozen=maybe'));
    expect(f.statuses).toEqual(['pending']);
    expect(f.frozen).toBe('');
  });

  it('include_inactive is only carried when true', () => {
    const on = parseOrderFilters(new URLSearchParams('include_inactive=true'));
    expect(on.include_inactive).toBe(true);
    expect(orderFiltersToSearchParams(on).get('include_inactive')).toBe('true');

    const off = parseOrderFilters(new URLSearchParams('include_inactive=false'));
    expect(off.include_inactive).toBe(false);
    expect(orderFiltersToSearchParams(off).has('include_inactive')).toBe(false);
  });

  it('shipment range survives the round trip', () => {
    const f = parseOrderFilters(new URLSearchParams('shipment_from=2025-06-02&shipment_to=2025-06-08'));
    const sp = orderFiltersToSearchParams(f);
    expect(sp.get('shipment_from')).toBe('2025-06-02');
    expect(sp.get('shipment_to')).toBe('2025-06-08');
    expect(hasOrderFilters(f)).toBe(true);
  });

  it('trims the search term on serialize and drops it when blank', () => {
    const f = emptyOrderFilters();
    f.q = '   ';
    expect(orderFiltersToSearchParams(f).has('q')).toBe(false);
    f.q = '  acme ';
    expect(orderFiltersToSearchParams(f).get('q')).toBe('acme');
  });
});
