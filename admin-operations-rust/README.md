# admin-operations-rust

Rust backend service for Meals on the Move admin operations. Deployed as a
separate Railway service, called by the SvelteKit service over Railway's
private network via HMAC-signed internal auth headers.

## Workspace layout

| Crate | Purpose |
|---|---|
| `domain` | Pure types (role, errors, auth context). No I/O. |
| `db` | `sqlx::PgPool` wrapper + migrations runner. |
| `excel` | `calamine` (import) + `rust_xlsxwriter` (export). |
| `pdf` | `printpdf` (packing slip generator). |
| `api` | `axum` router, HTTP handlers, auth middleware, `main.rs`. |

## Migrations

`sqlx::migrate!` embeds migrations at compile time from
`admin-operations-rust/migrations/`, which is the single source of truth
(tracked in git). No sync step is needed. See `crates/db/src/lib.rs`.

Local development:
```sh
cargo check --workspace
```

## Running locally

```sh
# From repo root
pg-dev start                                       # Postgres 18 on 127.0.0.1:5432 (flake)
INTERNAL_AUTH_SECRET=dev-secret-change-me \
  DATABASE_URL="postgresql://..." \
  cargo run -p api                                 # serves on :8080
curl -i http://localhost:8080/healthz
```

## Internal auth contract

See `../docs/internal-auth.md` for the full specification. Short version:

```
X-Internal-User:      <user_id>
X-Internal-Role:      admin | client
X-Internal-Company:   <uuid or empty string>
X-Internal-Timestamp: <unix seconds>
X-Internal-Nonce:     <random 16-byte hex>
X-Internal-Auth:      hex(HMAC-SHA256(secret, "user|role|company|ts|nonce"))
```

Rust rejects requests outside a ±60s skew window and caches seen nonces
in-memory for 60s to close the replay window.

## Status

**Phase 1: scaffold** — this commit. Workspace compiles, `/healthz` responds,
HMAC middleware verifies headers. No business
logic ported yet.

Next phases, in order (one sub-session each):
1. Excel import crate (port `src/lib/server/queries/imports.ts`)
2. Query layer per-domain (port `src/lib/server/queries/*.ts`)
3. Exports (packing slip PDF + xlsx exports)
4. Insights + financials
5. Cutover (delete Node query files)
