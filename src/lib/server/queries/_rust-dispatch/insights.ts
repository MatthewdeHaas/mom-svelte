// Rust domain: crates/api/src/insights.rs. Split out of the former _rust-dispatch.ts.

import type { InternalCaller } from '$lib/server/api-client';
import type {
	OrderSource,
	OrderStatus,
} from '$lib/types';
import { internalJson, filtersToQueryString } from './shared';

// -------------------------------------------------------------------
// INSIGHTS — admin-only analytics
//
// Rust owns these end-to-end: `require_admin` on every handler, 403
// for clients. All wire shapes are strings / numbers / date-strings
// only — no `Date` rehydration needed. `KpiMetrics` serializes with
// camelCase so wire keys land directly on the TS interface.
// -------------------------------------------------------------------

export interface KPIMetrics {
	totalMeals: number;
	totalMealsPriorWeek: number;
	weekOverWeekChange: number | null;
	statusCounts: Record<OrderStatus, number>;
	activeCompanies: number;
}

export interface VolumeSeries {
	date: string;
	total: number;
}

export interface TopRecipe {
	name: string;
	order_count: number;
	total_amount: number;
	percent_of_total: number;
}

export interface CompanyBreakdown {
	name: string;
	total_amount: number;
	order_count: number;
}

export interface SourceMix {
	order_source: OrderSource;
	total_amount: number;
	order_count: number;
}

export interface IngredientDemand {
	name: string;
	total_amount: number;
	unit: string;
	allergens: string;
}

export interface AttendanceDayRate {
	date: string;
	attending: number;
	total: number;
	rate: number;
}

export interface AttendanceByCompany {
	company_name: string;
	attending: number;
	total: number;
	rate: number;
}

export async function getKPIMetrics(
	from: string,
	to: string,
	priorFrom: string,
	priorTo: string,
	caller: InternalCaller,
): Promise<KPIMetrics> {
	const qs = filtersToQueryString({ from, to, prior_from: priorFrom, prior_to: priorTo });
	return internalJson<KPIMetrics>(`/api/insights/kpi${qs}`, caller);
}

export async function getOrderVolumeSeries(
	from: string,
	to: string,
	granularity: 'daily' | 'weekly',
	caller: InternalCaller,
): Promise<VolumeSeries[]> {
	const qs = filtersToQueryString({ from, to, granularity });
	return internalJson<VolumeSeries[]>(`/api/insights/volume${qs}`, caller);
}

export async function getTopRecipes(
	from: string,
	to: string,
	limit: number,
	caller: InternalCaller,
): Promise<TopRecipe[]> {
	const qs = filtersToQueryString({ from, to, limit });
	return internalJson<TopRecipe[]>(`/api/insights/top-recipes${qs}`, caller);
}

export async function getCompanyBreakdown(
	from: string,
	to: string,
	caller: InternalCaller,
): Promise<CompanyBreakdown[]> {
	const qs = filtersToQueryString({ from, to });
	return internalJson<CompanyBreakdown[]>(`/api/insights/companies${qs}`, caller);
}

export async function getSourceMix(
	from: string,
	to: string,
	caller: InternalCaller,
): Promise<SourceMix[]> {
	const qs = filtersToQueryString({ from, to });
	return internalJson<SourceMix[]>(`/api/insights/source-mix${qs}`, caller);
}

export async function getIngredientDemand(
	from: string,
	to: string,
	caller: InternalCaller,
): Promise<IngredientDemand[]> {
	const qs = filtersToQueryString({ from, to });
	return internalJson<IngredientDemand[]>(`/api/insights/ingredients${qs}`, caller);
}

export async function getAttendanceRate(
	from: string,
	to: string,
	caller: InternalCaller,
): Promise<AttendanceDayRate[]> {
	const qs = filtersToQueryString({ from, to });
	return internalJson<AttendanceDayRate[]>(`/api/insights/attendance${qs}`, caller);
}

export async function getAttendanceByCompany(
	from: string,
	to: string,
	caller: InternalCaller,
): Promise<AttendanceByCompany[]> {
	const qs = filtersToQueryString({ from, to });
	return internalJson<AttendanceByCompany[]>(`/api/insights/attendance-by-company${qs}`, caller);
}
