// Barrel for the Rust dispatch wrappers. Imports from
// '$lib/server/queries/_rust-dispatch' resolve here. One module per Rust
// domain in crates/api/src; shared helpers live in ./shared.
// -------------------------------------------------------------------
// Domain wrappers — one per route-reachable function. The pattern
// mirrors the deleted SQL files' Rust-dispatch branches exactly, with
// `db` dropped and `caller` non-optional.
// -------------------------------------------------------------------

export {
	internalFetch,
	internalJson,
	isInternalApiError,
	serializeFilters,
	filtersToQueryString,
	dateToIso,
	normalizeBody
} from './shared';
export type { InternalCaller } from './shared';

export * from './invites';
export * from './allergens';
export * from './companies';
export * from './persons';
export * from './menus';
export * from './insights';
export * from './financials';
export * from './ingredients';
export * from './recipes';
export * from './orders';
export * from './admins';
