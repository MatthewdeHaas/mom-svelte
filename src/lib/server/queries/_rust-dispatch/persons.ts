// Rust domain: crates/api/src/persons.rs. Split out of the former _rust-dispatch.ts.

import type { InternalCaller } from '$lib/server/api-client';
import type {
	Allergen,
	Attendance,
	AttendanceWithPerson,
	InsertPerson,
	Person,
	PersonWithAllergens,
	UpdatePerson,
	UpsertAttendance,
} from '$lib/types';
import { internalJson, internalJsonOrNull, filtersToQueryString, normalizeBody, isoToDate } from './shared';

// -----
// persons + attendance — per-company data; the Rust side scopes
// client callers to their own company (404 on cross-company reads,
// same "lie about existence" rule as orders/companies).
//
// Wire-shape note: `Attendance.serving_date` is a `Date` in the TS
// surface (pg driver maps `DATE` → `Date`), but Rust emits ISO
// `YYYY-MM-DD`. The SQL path tests assert `instanceof Date` on the
// upsert return value, so we rehydrate wire strings back to `Date`
// before returning.
// -----

/** Rehydrate `serving_date` on a single attendance payload. */
function hydrateAttendance<T extends { serving_date: unknown }>(row: T): T {
	return { ...row, serving_date: isoToDate(row.serving_date) };
}

/** GET /api/persons?company_id=…&include_inactive=… — ordered `name ASC`. */
export async function getPersonsByCompany(
	companyId: string,
	opts: { includeInactive?: boolean } = {},
	caller: InternalCaller
): Promise<Person[]> {
	const qs = filtersToQueryString({
		company_id: companyId,
		include_inactive: opts.includeInactive,
	});
	return internalJson<Person[]>(`/api/persons${qs}`, caller);
}

/** GET /api/persons/:id — 404 → null. */
export async function getPersonById(
	id: string,
	opts: { includeInactive?: boolean } = {},
	caller: InternalCaller
): Promise<Person | null> {
	const qs = filtersToQueryString({ include_inactive: opts.includeInactive });
	return internalJsonOrNull<Person>(`/api/persons/${id}${qs}`, caller);
}

/** GET /api/persons/:id/with-allergens — 404 → null. */
export async function getPersonWithAllergens(
	id: string,
	opts: { includeInactive?: boolean } = {},
	caller: InternalCaller
): Promise<PersonWithAllergens | null> {
	const qs = filtersToQueryString({ include_inactive: opts.includeInactive });
	return internalJsonOrNull<PersonWithAllergens>(
		`/api/persons/${id}/with-allergens${qs}`,
		caller
	);
}

/** GET /api/persons/with-allergens?company_id=… — list with embedded allergens. */
export async function getPersonsWithAllergensByCompany(
	companyId: string,
	opts: { includeInactive?: boolean } = {},
	caller: InternalCaller
): Promise<PersonWithAllergens[]> {
	const qs = filtersToQueryString({
		company_id: companyId,
		include_inactive: opts.includeInactive,
	});
	return internalJson<PersonWithAllergens[]>(`/api/persons/with-allergens${qs}`, caller);
}

/** GET /api/persons/:id/allergens — ordered `name ASC`. */
export async function getPersonAllergens(
	personId: string,
	caller: InternalCaller
): Promise<Allergen[]> {
	return internalJson<Allergen[]>(`/api/persons/${personId}/allergens`, caller);
}

/** POST /api/persons. */
export async function createPerson(
	data: InsertPerson,
	caller: InternalCaller
): Promise<Person> {
	return internalJson<Person>('/api/persons', caller, {
		method: 'POST',
		body: JSON.stringify(normalizeBody(data as unknown as Record<string, unknown>))
	});
}

/** PATCH /api/persons/:id — 404 → null. */
export async function updatePerson(
	id: string,
	data: UpdatePerson,
	caller: InternalCaller
): Promise<Person | null> {
	return internalJsonOrNull<Person>(`/api/persons/${id}`, caller, {
		method: 'PATCH',
		body: JSON.stringify(normalizeBody(data as unknown as Record<string, unknown>))
	});
}

/** POST /api/persons/:id/deactivate — soft delete; 404 → null. */
export async function deactivatePerson(
	id: string,
	caller: InternalCaller
): Promise<Person | null> {
	return internalJsonOrNull<Person>(`/api/persons/${id}/deactivate`, caller, {
		method: 'POST',
	});
}

/** POST /api/persons/:id/allergens/:allergen_id — idempotent via ON CONFLICT. */
export async function addPersonAllergen(
	personId: string,
	allergenId: string,
	caller: InternalCaller
): Promise<void> {
	await internalJson<void>(
		`/api/persons/${personId}/allergens/${allergenId}`,
		caller,
		{ method: 'POST' }
	);
}

/** DELETE /api/persons/:id/allergens/:allergen_id — idempotent. */
export async function removePersonAllergen(
	personId: string,
	allergenId: string,
	caller: InternalCaller
): Promise<void> {
	await internalJson<void>(
		`/api/persons/${personId}/allergens/${allergenId}`,
		caller,
		{ method: 'DELETE' }
	);
}

/** PUT /api/persons/:id/allergens — replace full set. Transactional on server. */
export async function setPersonAllergens(
	personId: string,
	allergenIds: string[],
	caller: InternalCaller
): Promise<void> {
	await internalJson<void>(`/api/persons/${personId}/allergens`, caller, {
		method: 'PUT',
		body: JSON.stringify({ allergen_ids: allergenIds }),
	});
}

/**
 * GET /api/attendance?company_id=…&serving_date=YYYY-MM-DD — rows with
 * person embedded. Rehydrates `serving_date` back to `Date` to match
 * the pg driver's shape (tests assert `instanceof Date`).
 */
export async function getAttendanceByDate(
	companyId: string,
	servingDate: Date,
	caller: InternalCaller
): Promise<AttendanceWithPerson[]> {
	const qs = filtersToQueryString({
		company_id: companyId,
		serving_date: servingDate,
	});
	const rows = await internalJson<AttendanceWithPerson[]>(`/api/attendance${qs}`, caller);
	return rows.map(hydrateAttendance);
}

/** POST /api/attendance — single-row upsert. Rehydrates `serving_date`. */
export async function upsertAttendance(
	data: UpsertAttendance,
	caller: InternalCaller
): Promise<Attendance> {
	const row = await internalJson<Attendance>('/api/attendance', caller, {
		method: 'POST',
		body: JSON.stringify(normalizeBody(data as unknown as Record<string, unknown>))
	});
	return hydrateAttendance(row);
}

/**
 * POST /api/attendance/batch — bulk upsert. Rust returns 204 for both
 * empty and populated batches; empty-batch no-op is handled server-side.
 */
export async function upsertAttendanceBatch(
	records: UpsertAttendance[],
	caller: InternalCaller
): Promise<void> {
	await internalJson<void>('/api/attendance/batch', caller, {
		method: 'POST',
		body: JSON.stringify({
			records: records.map((r) =>
				normalizeBody(r as unknown as Record<string, unknown>)
			),
		}),
	});
}
