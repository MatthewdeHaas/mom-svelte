// Filter state for the admin orders page. The URL is the source of truth:
// `parseOrderFilters` reads it, `orderFiltersToSearchParams` writes it.
// Multi-select values are comma-separated (`statuses=pending,confirmed`),
// matching the Rust `OrderFilters` CSV fields. Legacy single-value params
// (`status`, `company_id`, `order_source`) are still read so old links work.

import type { OrderSource, OrderStatus } from '$lib/types';

export interface OrderListFilters {
	q: string;
	statuses: OrderStatus[];
	company_ids: string[];
	order_sources: OrderSource[];
	serving_from: string;
	serving_to: string;
	shipment_from: string;
	shipment_to: string;
	frozen: '' | 'true' | 'false';
	chilled: '' | 'true' | 'false';
	include_inactive: boolean;
}

export function emptyOrderFilters(): OrderListFilters {
	return {
		q: '',
		statuses: [],
		company_ids: [],
		order_sources: [],
		serving_from: '',
		serving_to: '',
		shipment_from: '',
		shipment_to: '',
		frozen: '',
		chilled: '',
		include_inactive: false,
	};
}

function csv(value: string | null): string[] {
	if (!value) return [];
	return value
		.split(',')
		.map((s) => s.trim())
		.filter(Boolean);
}

function tri(value: string | null): '' | 'true' | 'false' {
	return value === 'true' || value === 'false' ? value : '';
}

export function parseOrderFilters(sp: URLSearchParams): OrderListFilters {
	return {
		q: sp.get('q') ?? '',
		statuses: csv(sp.get('statuses') ?? sp.get('status')) as OrderStatus[],
		company_ids: csv(sp.get('company_ids') ?? sp.get('company_id')),
		order_sources: csv(sp.get('order_sources') ?? sp.get('order_source')) as OrderSource[],
		serving_from: sp.get('serving_from') ?? '',
		serving_to: sp.get('serving_to') ?? '',
		shipment_from: sp.get('shipment_from') ?? '',
		shipment_to: sp.get('shipment_to') ?? '',
		frozen: tri(sp.get('frozen')),
		chilled: tri(sp.get('chilled')),
		include_inactive: sp.get('include_inactive') === 'true',
	};
}

export function orderFiltersToSearchParams(f: OrderListFilters): URLSearchParams {
	const sp = new URLSearchParams();
	const q = f.q.trim();
	if (q) sp.set('q', q);
	if (f.statuses.length) sp.set('statuses', f.statuses.join(','));
	if (f.company_ids.length) sp.set('company_ids', f.company_ids.join(','));
	if (f.order_sources.length) sp.set('order_sources', f.order_sources.join(','));
	if (f.serving_from) sp.set('serving_from', f.serving_from);
	if (f.serving_to) sp.set('serving_to', f.serving_to);
	if (f.shipment_from) sp.set('shipment_from', f.shipment_from);
	if (f.shipment_to) sp.set('shipment_to', f.shipment_to);
	if (f.frozen) sp.set('frozen', f.frozen);
	if (f.chilled) sp.set('chilled', f.chilled);
	if (f.include_inactive) sp.set('include_inactive', 'true');
	return sp;
}

export function hasOrderFilters(f: OrderListFilters): boolean {
	return (
		f.q.trim() !== '' ||
		f.statuses.length > 0 ||
		f.company_ids.length > 0 ||
		f.order_sources.length > 0 ||
		f.serving_from !== '' ||
		f.serving_to !== '' ||
		f.shipment_from !== '' ||
		f.shipment_to !== '' ||
		f.frozen !== '' ||
		f.chilled !== '' ||
		f.include_inactive
	);
}
