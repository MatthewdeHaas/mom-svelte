# Meals on the Move — Admin Operations

SvelteKit 2 + Svelte 5 admin app. PostgreSQL via `pg`, Better Auth magic-link, Tailwind 4.

---

## Prerequisites

- Node.js 20+
- pnpm (`npm i -g pnpm`)
- Docker Desktop (for the dev database)
- `psql` CLI (for `db:reset-test` — ships with PostgreSQL client tools)

---

## First-time setup

```sh
pnpm install
pnpm exec playwright install chromium   # E2E browser binary

cp .env.example .env                    # fill in secrets (see .env.example)
pnpm db:reset-test                      # create meals_test + run migrations
```

The dev Docker database is managed separately — see [Dev environment](#dev-environment) below.

---

## Dev environment

All dev commands assume Docker Desktop is running.

| Command | What it does |
|---|---|
| `./scripts/up.sh` | Start Postgres (`pg-dev`), migrate, seed the admin, start the Rust API |
| `./scripts/down.sh` | Stop the Rust API and Postgres (data is kept) |
| `pnpm dev` | Start the Vite dev server (port 5173) |
| `pg-dev start` / `pg-dev stop` / `pg-dev status` | Manage only the local Postgres 18 |
| `pg-dev psql` | Open psql on the dev database |
| `pg-dev reset` | Delete the local database cluster (asks first) |
| `scripts/rust.sh --seed-admin` | Upsert admin users from `.env` (`ADMIN_EMAILS`); runs via `up.sh` |

Postgres 18 is provided by the flake, not Docker. Data is in `.nix-pg/` (gitignored). `pg-dev` listens on `127.0.0.1:5432`.

To run only the database:

```sh
pg-dev start
pnpm dev
```

---

## Testing

Tests use a separate `meals_test` database so they never touch dev data.

### One-time test DB setup

```sh
pnpm db:reset-test   # drop + recreate meals_test, run all migrations
```

Repeat this any time you add a migration or want a clean slate.

### Running tests

| Command | What it does |
|---|---|
| `pnpm test` | Unit + integration tests (328 tests, ~1 s) |
| `pnpm test:e2e` | Playwright E2E tests (29 tests, ~40 s) — starts its own dev server |
| `pnpm test:all` | Both suites in sequence |

All three commands load `.env.test` automatically — no env vars needed.

The E2E suite starts a Vite dev server automatically via `playwright.config.ts`. If port 5173 is already in use from a separate `pnpm dev` session, Playwright will reuse it.

### Killing a stuck dev server

The Playwright-managed server is killed when the test run ends normally. If it gets orphaned:

```sh
pkill -f "vite dev"
# or find the PID and kill manually:
lsof -i :5173
kill <PID>
```

---

## Database operations

| Command | What it does |
|---|---|
| `pnpm db:reset-test` | Drop + recreate `meals_test`, apply all migrations |
| `pnpm migrate` | Apply pending migrations to `meals_test` (reads `.env.test`) |
| `pg-dev reset` | Delete the local dev database cluster (destructive; asks first) |

To wipe and rebuild the **dev** database:

```sh
pg-dev reset                    # deletes .nix-pg/data (asks first)
./scripts/up.sh                 # re-initialises, migrates, seeds admin
```

---

## Scripts reference

| Script | File | Notes |
|---|---|---|
| `up.sh` / `down.sh` | `scripts/up.sh`, `scripts/down.sh` | Start/stop Postgres (`pg-dev`) and the Rust API; the API migrates on startup |
| `reset-test-db.sh` | `scripts/reset-test-db.sh` | Wipe + rebuild `meals_test` (runs `sqlx migrate run` internally) |
| `api seed-admin` | `admin-operations-rust/crates/api/src/seed_admin.rs` | Upsert admin users from `ADMIN_EMAILS` |

---

## Environment files

| File | Purpose | Committed? |
|---|---|---|
| `.env` | Dev secrets (Docker DB, real Resend key, prod Better Auth URL) | No |
| `.env.test` | Test DB + placeholder secrets for unit/integration/E2E | Yes |
| `.env.example` | Template — copy to `.env` and fill in values | Yes |
