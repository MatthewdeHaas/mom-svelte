# Architecture Walkthrough & Debugging Map

## 1. What Changed in the Refactor (Post-`aceab7bd`)
1. **Two-Service Split**: SvelteKit (`src/`) became a thin UI + Better Auth BFF. All domain queries, Excel/PDF exports (`excel`, `pdf` crates), and production DB migrations (`1bd04c13`) moved into `admin-operations-rust/`.
2. **Cutover (`3bfb387e`)**: SvelteKit's local SQL query files were removed/replaced by `src/lib/server/queries/_rust-dispatch.ts`. Every domain call now requires `InternalCaller` and hits Rust over HTTP.
3. **Feature Flags Cleanup (`e6b99813`, `75491cf5`)**: The `/admin/flags` UI surface was removed and `insights` was unflagged, though the Rust `flags` crate and `/api/flags*` routes still exist.
4. **Local Dev Loop (`9ac6ee07`, `0cdb668d`)**: `scripts/up.sh` / `scripts/down.sh` run Postgres in Docker Compose while the Rust API and SvelteKit run host-side via Nix.

---

## 2. End-to-End Request Walkthrough (Example: `GET /admin/recipes`)

### Layer 1: SvelteKit Ingress & Auth (`src/hooks.server.ts`)
- `handleRequestId`: Reads or mints `X-Request-Id` (`locals.requestId`), echoes it on the response.
- `handleBetterAuth`: Calls `auth.api.getSession({ headers })` (`src/lib/server/auth.ts`, backed by `pg` pool in `src/lib/server/db/index.ts`). Populates `locals.user` and `locals.session`.
- `handleLogging`: Logs `{ requestId, method, pathname, status, ms }` via `pino` (`src/lib/server/logger.ts`).

### Layer 2: SvelteKit Route & Dispatch (`src/routes/admin/recipes/+page.server.ts`)
- Calls `callerFromLocals(locals)` (`src/lib/server/api-client.ts`) → builds `InternalCaller { userId, role, companyId }`. Throws if `locals.user` is null.
- Calls `getRecipesWithIngredientsPaginated(..., caller)` in `src/lib/server/queries/_rust-dispatch.ts`.

### Layer 3: HMAC Signing & Internal HTTP (`src/lib/server/api-client.ts`)
- `internalFetch(path, caller, opts)` signs the request with 6 `X-Internal-*` headers using `INTERNAL_AUTH_SECRET` (timestamp, nonce, user id, role, company id, HMAC-SHA256 signature).
- Forwards `X-Request-Id` (deliberately excluded from HMAC payload so proxies don't break signatures).
- Non-2xx responses from Rust are parsed into `InternalApiError(status, code, message)`.

### Layer 4: Rust Axum Router & Middleware (`admin-operations-rust/crates/api/src/lib.rs`)
- Public routes: `/healthz`, `/healthz/deep`.
- `/api/*` sub-router sits behind `auth::hmac_middleware` (`crates/api/src/auth.rs`):
  - Verifies 60s timestamp window.
  - Verifies HMAC-SHA256 signature **before** inserting nonce into `DashMap` replay cache.
  - Extracts `InternalAuth { user_id, role, company_id }` into request extensions.
- Wrapped in `SetRequestIdLayer`, `TraceLayer`, and `PropagateRequestIdLayer`.

### Layer 5: Handler → DB (`crates/api/src/recipes.rs` → `crates/db/src/queries/recipes.rs`)
- Handler extracts `State(state): State<AppState>`, `Extension(auth): Extension<InternalAuth>`, and query/JSON params.
- Calls `db::queries::recipes::*` with `&state.pool` (`sqlx::PgPool`).
- Returns `Result<Json<T>, ApiError>`.

### Layer 6: Error Boundary (`crates/api/src/error.rs`)
- `DomainError::NotFound` → `404 { "error": "not_found", "message": "not found" }`
- `DomainError::Forbidden` → `403 { "error": "forbidden", "message": "forbidden" }`
- `DomainError::Validation(m)` → `400 { "error": "validation", "message": m }`
- `DomainError::Conflict(m)` → `409 { "error": "conflict", "message": m }`
- `sqlx::Error` / `anyhow::Error` → `500 { "error": "internal", "message": "internal error" }` (full error logged via `tracing::error!`).

---

## 3. Debugging & Inspection Map
- **Where state lives**:
  - Auth sessions: Postgres (Better Auth tables), queried by SvelteKit (`src/lib/server/db/index.ts`).
  - Domain data: Postgres, queried exclusively by Rust (`admin-operations-rust/crates/db/`).
  - Nonce replay cache: In-memory `DashMap` in Rust `AppState` (60s TTL).
- **Main failure points**:
  1. **401 from Rust**: Clock skew >60s, mismatched `INTERNAL_AUTH_SECRET`, or canonical payload drift between `api-client.ts` and `auth.rs`.
  2. **500 `internal error` from Rust**: `sqlx::Error` is intentionally masked on the wire. Always grep Rust `tracing` logs by `request_id` (`X-Request-Id`).
  3. **Migrations**: `sqlx::migrate!` embeds `admin-operations-rust/migrations/` at compile time (single source of truth).
  4. **Flags removed (Step 1, `7af43005`)**: `crates/flags`, `/api/flags*`, and `useRustBackend()` are gone. There is no feature-flag gate anywhere.

---

## 4. Session Change Log

- `b6f3adbd`: removed stale SQL-fallback comments in `_rust-dispatch.ts`; deleted `crates/flags-tui/`.
- `0d4d238f`: migrations now live in `admin-operations-rust/migrations/` (tracked). Removed `scripts/sync-rust-migrations.sh` and `rust:sync-migrations`.
- `7af43005`: removed the feature-flag surface (`crates/flags`, `/api/flags*`, `FLAGS_SNAPSHOT_USER_ID`, `useRustBackend()`).
- `4ecd8138`: `flake.nix` no longer stages `scripts/migrations`; restored `cargoToml`/`cargoLock` so `api` builds.
- `b1a1c6f0`: Node 26 across flake, CI, and Dockerfile (Corepack removed, pnpm via npm). Seeding is no longer run at web startup (`pnpm seed:admin` as a one-off).
- Step 4 (this commit): `docker-compose.dev.yaml` renamed to `compose.yaml` so bare `docker compose` works. Prod GHCR names lowercased. Dead flag docs removed. Stale `scripts/migrations` / `sync-rust-migrations` references fixed in `lint-migrations.ts` and `rust-sqlx-prepare.sh`.

- Step 5 (this commit): Rust API image is now a Nix output (`nix build .#api-image`, a `buildLayeredImage` wrapping `api-static` + cacert, user 1000). `release.yaml` loads it and pushes `:latest` + `:<sha>`. The Debian `admin-operations-rust/Dockerfile` is deleted. The web Dockerfile is renamed `Dockerfile.prod`, and its `BETTER_AUTH_*` build ARG/ENV lines are replaced by inline placeholders.

## 5. Known Remaining Items

- `api-image` / `api-static` can't be evaluated or built on the Mac (x86_64-linux only, no Linux builder). First proof is a CI run of `release.yaml` (`workflow_dispatch`).
- `ci.yaml` has four pre-existing `SC2086` info notes from actionlint (`STORE_PATH=$(pnpm store path ...)`). Not touched.
- Historical handoff docs still mention Node 22 and `SEED_ADMIN` (`docs/handoff-ghcr-artifacts.md`, `docs/track-4a-summary.md`). Left as-is on purpose.
- `DashMap` nonce cache is per process. Fine for one replica, unsafe for more.
- `auth.ts` raw `SELECT role FROM "user"` is the only SvelteKit SQL outside Better Auth (auth-owned table).
