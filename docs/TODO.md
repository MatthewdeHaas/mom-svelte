# TODO

Application-level cleanup, in priority order. Items marked **Dropped** were
reviewed and are not planned. CI/CD and infrastructure items are tracked
elsewhere.

## Open

### 1. Generate TypeScript types from the Rust API

`src/lib/types.ts` (405 lines, 51 exported types) mirrors the Rust structs by
hand. A field rename in Rust compiles fine and fails only at runtime.

- Preferred: derive `ts-rs` on the response and request structs in
  `admin-operations-rust/crates/api` and `crates/db`, and write the output to
  `src/lib/generated/`.
- Alternative: utoipa for an OpenAPI document, then `openapi-typescript`.
- Done when: `src/lib/types.ts` re-exports the generated types, and a check
  fails when the generated files are stale.

### 2. Split `_rust-dispatch.ts` by domain

`src/lib/server/queries/_rust-dispatch.ts` is 1,751 lines and holds every
wrapper for every domain. Split it into one module per Rust domain
(`orders.ts`, `recipes.ts`, `companies.ts`, …), using the same names as the
modules in `crates/api/src`. Keep a barrel `index.ts` so imports don't change.
Pure move, no behaviour change.

### 3. Extract components from long pages, when touching them

Pages over 500 lines:

- `src/routes/admin/menus/[id]/+page.svelte` (807)
- `src/routes/admin/companies/[id]/+page.svelte` (701)
- `src/routes/admin/recipes/new/+page.svelte` (696)
- `src/routes/admin/orders/+page.svelte` (690)

Extract a component only when a change already touches that section. No
standalone sweep.

## Dropped

- **Remove `src/lib/server/db`.** The pool is used by Better Auth and by the
  health probes. The original item also had the wrong path.
- **Admin email and password as Railway variables.** Superseded: admins are
  managed at `/admin/team`, and `ADMIN_EMAILS` only drives the bootstrap seed.
- **Rename the `admin-operations-rust/` directory.** Cosmetic. It touches the
  flake, CI paths, Cargo and the docs for no functional gain.
- **Merge `domain` into `api`.** `db`, `excel` and `pdf` depend on `domain`,
  so merging would create a cycle.
- **Rename `excel` and `pdf`.** Cosmetic. Revisit only together with a
  directory rename.
- **Remove "rust" from SvelteKit names.** About 90 mentions, mostly comments.
  Rename individual files when you're already editing them.
- **Unique-constraint error handling in SvelteKit.** Done in Rust. The
  `allergens`, `companies`, `ingredients` and `invites` handlers map
  Postgres `23505` to 409. Nothing in `src/` checks `23505`.
