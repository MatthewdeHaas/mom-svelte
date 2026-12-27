# TODO

Application-level cleanup, in priority order. Items marked **Dropped** were
reviewed and are not planned. CI/CD and infrastructure items are tracked
elsewhere.

## Open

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

## Done

### 1. Generate TypeScript types from the Rust API (#33)

ts-rs derives on the orders and recipes structs in `crates/db` and
`crates/api`. Output is in `src/lib/generated/`. `pnpm types:check` fails when
it is stale. Decision log and local-dev notes are in `docs/architecture.md`.

Still hand-written in `src/lib/types.ts`: companies, menus, ingredients,
persons, invites, financials and excel. Extend the derives domain by domain.
Dates there are still `Date`, which is the app shape the BFF produces. Revisit
when the conversion moves.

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
