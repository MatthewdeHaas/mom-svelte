# Architecture

System overview for new contributors. The code is the source of truth —
sections point at files, not snippets.

## Topology

Two Railway services on the same private network, sharing one Postgres:

- **SvelteKit** (Node). Serves the browser UI, SSRs every page, owns the
  auth session. Nix-built OCI image (`.#web-image`).
- **Rust API** (`admin-operations-rust/`). Owns every business query and
  every write. Not publicly reachable; only SvelteKit talks to it.
  Nix-built OCI image (`nix build .#api-image`).

Standing directive: **business logic in Rust, HTTP transport in TypeScript**.

## HTTP boundary

Every `+page.server.ts` resolves a caller from `locals.user` and calls
`internalFetch`. No SQL, no domain logic in TypeScript.

- Caller + signer: `src/lib/server/api-client.ts:50` (`callerFromLocals`),
  `src/lib/server/api-client.ts:72` (`internalFetch`).
- Rust binary entry: `admin-operations-rust/crates/api/src/main.rs:15`.
- Router (every endpoint listed here): `admin-operations-rust/crates/api/src/lib.rs:50`.

Representative round-trip for `GET /api/orders/paginated`:

```
Browser → src/routes/admin/orders/+page.server.ts:12  (load)
       → getOrdersPaginated(...)  (dispatch wrapper)
       → api-client.ts:72 internalFetch         [HMAC-sign 6 headers]
       → api/src/auth.rs:180 verify_internal_auth
       → api/src/orders.rs:179 list_paginated
       → db::queries::orders::list_paginated    (sqlx)
       → Postgres
```

## Internal auth

HMAC-SHA256 over `user|role|company|timestamp|nonce`, 60-second skew
window, in-memory nonce cache. **Full protocol:** `docs/internal-auth.md`.
Verifier at `admin-operations-rust/crates/api/src/auth.rs:180`
(middleware) and `:203` (core verifier).

## Crate map

From `admin-operations-rust/Cargo.toml:3`:

- **`domain`** — enums, DTOs, warning taxonomy. No I/O.
- **`db`** — pool + `sqlx::migrate!` + query modules. Entry:
  `admin-operations-rust/crates/db/src/lib.rs:1`.
- **`excel`** — xlsx importer and exporters. Entry:
  `admin-operations-rust/crates/excel/src/import.rs:1`.
- **`pdf`** — packing-slip PDFs. Entry:
  `admin-operations-rust/crates/pdf/src/lib.rs`.
- **`api`** — axum router, HMAC middleware, handlers. Entry:
  `admin-operations-rust/crates/api/src/lib.rs:1`.

## Migration ledger (single-migrator architecture)

Rust is the sole migrator. One source directory
(`admin-operations-rust/migrations/`), one ledger (`_sqlx_migrations`, SHA-384
checksums), one codepath (`db::migrate` at
`admin-operations-rust/crates/db/src/lib.rs:45`).

The Rust crate reads the migrations directly from its own tree
(`admin-operations-rust/migrations/`), so there is no copy or sync step.
`sqlx::migrate!` embeds bytes at compile time; keep the directory inside
the crate so it is inside the Docker build context.

In production the Rust API runs `sqlx::migrate!` on binary startup
(`admin-operations-rust/crates/api/src/main.rs` → `serve`'s call to
`db::migrate`). In dev + CI the same binary is invoked as
`./admin-operations-rust/target/release/api migrate` (or `sqlx migrate
run --source migrations` inside the Rust workspace, which uses the
same `_sqlx_migrations` ledger). Idempotent — second-mover skips.

**History:** a Node migrator (`scripts/migrate.ts`, SHA-256 ledger)
coexisted with the Rust migrator through 2026-10-16. The two ledgers
drifted on prod and crashlooped the Rust API on boot. Collapsed to
Rust-only; Node migrator deleted.

## Byte-identical exports

xlsx and PDF exports must produce byte-identical bytes for the same
semantic input. Pinned by two post-processors:

- xlsx: `admin-operations-rust/crates/excel/src/determinism.rs:41`
  (`pin_xlsx_bytes`) — ZIP entry mtimes to DOS epoch, compression
  level 6, scrub `"Unknown"` from `docProps/core.xml`.
- PDF: `admin-operations-rust/crates/pdf/src/determinism.rs:38`
  (`pin_pdf_bytes`) — pin trailer `/ID` and XMP `InstanceID`.

Regression guards: three byte-identity tests in
`admin-operations-rust/crates/api/tests/exports.rs` seed data, hit the
endpoint twice, compare sha256 digests.

## Local dev

```sh
pg-dev start                                                      # Postgres 18 (flake)
pnpm dev                                                          # SvelteKit on 5173
bash -c '. .direnv/flake-profile-*.rc && cd admin-operations-rust && cargo run -p api'
```

Set `RUST_API_URL=http://localhost:8080` and `INTERNAL_AUTH_SECRET`
(≥32 bytes) in `.env`. The Rust binary refuses to start without the
latter (`admin-operations-rust/crates/api/src/main.rs:61`).

## Testing

Three layers:

- **Vitest integration** — `pnpm test`. Transaction-rollback pattern
  under `tests/integration/`.
- **Rust integration** — `cargo test --workspace`. Each test gets a
  fresh DB via `#[sqlx::test(migrations = "../../migrations")]`.
  Fixtures under `admin-operations-rust/crates/api/tests/`.
- **Playwright e2e** — `pnpm test:e2e`. Boots both services on 5174/8081
  against a shared DB. The Rust binary is pre-built in `globalSetup`
  (`tests/e2e/global-setup.ts:108`); `playwright.config.ts:60` starts
  both webServers in parallel. The migration-ledger reconciliation
  (above) also lives in `globalSetup`.

**Not covered here:** per-track history, every endpoint, every
migration. Grep the file paths above.
