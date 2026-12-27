# AGENTS.md — admin-operations-svelte

## Project Overview
Meals on the Move operations & client portal. Two-service architecture:
1. **SvelteKit (`src/`)**: UI, Better Auth session management, and BFF proxy.
2. **Rust API (`admin-operations-rust/`)**: Axum HTTP service owning all domain logic, PostgreSQL (`sqlx`) queries, Excel/PDF generation, and production DB migrations.

**Important**: SvelteKit does **not** run domain SQL queries anymore. All domain reads/writes go through `src/lib/server/queries/_rust-dispatch.ts` → `src/lib/server/api-client.ts` → Rust `/api/*` over HMAC-signed internal HTTP.

## Environment & Tooling (macOS + Nix)
- No Homebrew or global toolchains. Enter the dev shell via `direnv` / `nix develop` (`flake.nix`).
- Local dev loop: `scripts/up.sh` / `scripts/down.sh`. Postgres 18 is run by `pg-dev` from `flake.nix` (state in `.nix-pg/`). The Rust API and SvelteKit run host-side via Nix. There is no Docker for local dev.
- DB migrations live in `admin-operations-rust/migrations/` and are embedded at compile time by Rust (`sqlx::migrate!`).

## Key Paths
- **SvelteKit hooks & auth**: `src/hooks.server.ts`, `src/lib/server/auth.ts` (Better Auth + `pg` pool in `src/lib/server/db/index.ts`)
- **SvelteKit → Rust bridge**:
  - `src/lib/server/api-client.ts` (`callerFromLocals`, `internalFetch`, HMAC signer)
  - `src/lib/server/queries/_rust-dispatch.ts` (domain wrappers called by `+page.server.ts` / `+server.ts`)
- **Rust workspace (`admin-operations-rust/crates/`)**:
  - `api/src/lib.rs` (Axum router, `TraceLayer`, `PropagateRequestIdLayer`, HMAC middleware)
  - `api/src/auth.rs` (HMAC verification, 60s timestamp window, `DashMap` nonce replay cache, `InternalAuth` extractor)
  - `api/src/error.rs` (`ApiError` → `{ "error": code, "message": string }`)
  - `api/src/*.rs` (HTTP handlers)
  - `db/src/queries/*.rs` (`sqlx` queries)
  - `domain/src/lib.rs` (`Role`, `DomainError`)
  - `excel/` & `pdf/` (`.xlsx` import/export, packing-slip PDF)

## Invariants & Gotchas
- **HMAC contract**: `src/lib/server/api-client.ts` and `admin-operations-rust/crates/api/src/auth.rs` must stay in sync. Any mismatch returns `401`.
- **Error propagation**: Rust `ApiError` hides `sqlx::Error` / `anyhow::Error` behind `500 { "error": "internal", "message": "internal error" }` (details logged via `tracing`). SvelteKit `internalFetch` throws `InternalApiError(status, code, message)`.
- **No SQL fallback**: `_rust-dispatch.ts` forwards every call to Rust; there is no local SQL path.
- **Migrations**: embedded at compile time from `admin-operations-rust/migrations/`. Adding a migration requires recompiling the `db` crate (`cargo` detects changes via `sqlx::migrate!`).
- **Request correlation**: `X-Request-Id` is minted in `src/hooks.server.ts`, forwarded by `api-client.ts` (not HMAC-signed), and propagated by `tower_http` in Rust.

## Verification Commands
- SvelteKit typecheck: `pnpm check`
- Rust check/test: `cargo check --workspace` / `cargo test --workspace` (inside `admin-operations-rust/`)
- E2E: Playwright (`pnpm test:e2e`)
