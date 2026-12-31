# Meals on the Move — Admin Operations

The admin and client portal for Meals on the Move. A SvelteKit app handles
the UI and sign-in. A Rust API owns the data, the spreadsheet import and the
exports. Both talk to one Postgres 18 database.

Architecture and decisions: [`docs/architecture.md`](docs/architecture.md).

---

## Prerequisites

- **Nix with flakes enabled.** The devShell supplies Node 26, pnpm, the Rust
  toolchain, `sqlx-cli`, `psql` and Postgres 18. Nothing else is installed
  globally, and Docker isn't needed.
- **direnv (recommended).** `.envrc` contains `use flake`, so run `direnv
  allow` once and the devShell loads whenever you're in the repo.

Without direnv, prefix commands with `nix develop --command`.

---

## First run

```sh
cp .env.example .env        # then fill in the values listed below
pnpm install                # once
./scripts/up.sh             # Postgres, migrations, admin seed, Rust API
pnpm dev                    # in a second terminal; SvelteKit on :5173
```

Open <http://localhost:5173/login> and sign in with `OWNER_EMAIL` and
`OWNER_INITIAL_PASSWORD`.

Values `.env` needs for local development:

| Variable | Value |
|---|---|
| `BETTER_AUTH_SECRET` | any random string; `openssl rand -hex 32` |
| `BETTER_AUTH_URL` | `http://localhost:5173` |
| `INTERNAL_AUTH_SECRET` | at least 32 bytes; the same value is read by both services |
| `RUST_API_URL` | `http://localhost:8080` |
| `OWNER_EMAIL` | the admin's email address |
| `OWNER_INITIAL_PASSWORD` (local only) | at least 10 characters |
| `POSTGRES_USER`, `POSTGRES_DB` | used by `pg-dev`; the example file uses `postgres` and `meals_dev` |

`RESEND_API_KEY` and `EMAIL_FROM` are only needed to send email (magic links,
new-admin invites). Sign-in works without them.

---

## What running the stack does

Three processes run during development:

| Process | Port | Started by |
|---|---|---|
| Postgres 18 (`pg-dev`) | 5432, `127.0.0.1` only | `up.sh` |
| Rust API | 8080 | `up.sh` |
| SvelteKit (Vite) | 5173 | you, with `pnpm dev` |

`./scripts/up.sh` runs these steps in order:

1. **Load `.env`** and export the Postgres settings `pg-dev` needs.
2. **Start Postgres.** On the first run, `pg-dev` creates the cluster under
   `.nix-pg/data`. It then starts Postgres, waits until it accepts
   connections, and creates the database if it doesn't exist. The cluster
   uses trust authentication on localhost, so the password isn't checked.
3. **Run migrations** with `api migrate`. The Rust API owns the schema, and
   the migrations are embedded in the binary. A fresh database gets every
   table here, so the later steps can rely on them.
4. **Seed the owner** with `api seed-owner --reset-password`. It creates the
   user from `OWNER_EMAIL` and reads the password from stdin. `up.sh` pipes
   `OWNER_INITIAL_PASSWORD` in locally. Production uses a prompt instead.
5. **Start the Rust API** in the background, on port 8080. Its log is
   `admin-operations-rust/.rust-api.log`.
6. **Seed companies and recipes** from `data/` (`scripts/seed-data.sh`),
   through the running API. Companies come from the orders workbook: every
   customer the importer reports as missing is created. Recipes come from the
   normalised recipes workbook and are upserted. The orders import needs both,
   because an orders file with any missing company or recipe inserts nothing.
   Then `data-doctor` maps each recipe name in the orders file onto the
   recipe sheet: exact and whitespace/case matches are remapped, and close typos
   are remapped when the digits are identical (`Scrambled Egg` → `Scrambled
   eggs`). Every decision is printed. The result is written to
   `data/<orders> - fixed.xlsx`, which is gitignored. The script ends by
   listing the recipe names still blocking the orders import. Those are real
   gaps and need a decision. Skip this step with `--no-data`. It's also skipped
   when `data/` doesn't exist.

Unless you pass `--no-follow`, `up.sh` then tails the API log.

`./scripts/down.sh` stops the Rust API and Postgres. Your data stays in
`.nix-pg/`. Running `up.sh` again is always safe.

`up.sh` does not start `pnpm dev`. SvelteKit runs in its own terminal, so
its logs don't mix with the API's.

Other `pg-dev` commands: `status`, `psql`, `stop`, and `reset`. `reset`
deletes the whole cluster and asks you to type `yes` first. `./scripts/up.sh
--fresh` does the same and then starts again.

Scripts take `--help`.

---

## Signing in

Local sign-in fails in a few predictable ways:

- **"Invalid email or password"** — the password in the database doesn't
  match `.env`. Restart with `./scripts/up.sh`, which re-applies
  `OWNER_INITIAL_PASSWORD`.
- **429, "Too many login attempts"** — the login throttle allows 5 failed
  attempts per email in 15 minutes. The counter is in memory. Restarting
  `pnpm dev` clears it.
- **"at least 10 characters"** — the seed refuses a shorter
  `OWNER_INITIAL_PASSWORD`. Choose a longer one.
- **Signed in, but the admin pages are missing** — the account's role isn't
  `admin`. Add the user on `/admin/team` as an existing admin, or check the
  `user` table.

Once signed in, change the password on `/admin/account`. Admins are managed on
`/admin/team`.

---

## Tests

| Command | What it runs |
|---|---|
| `pnpm test` | Vitest unit and integration tests. Loads `.env.test`. |
| `pnpm test:e2e` | Playwright. Starts its own SvelteKit on :5174 and Rust API on :8081. Run `pnpm exec playwright install chromium` once first. |
| `pnpm db:reset-test` | Drops and recreates the `meals_test` database, then applies migrations. Needs `psql`, which the devShell provides. |
| `cargo test --workspace` | Rust tests, from `admin-operations-rust/`. Each test gets a fresh database, so `DATABASE_URL` must point at a running Postgres (`pg-dev start` is enough). |

If you stop a test run partway, a Vite server can stay on :5173. Stop it
with `pkill -f "vite dev"`.

---

## Repository map

| Path | What's there |
|---|---|
| `src/routes/` | SvelteKit pages and form actions. `admin/` and `client/` are the two areas. |
| `src/lib/server/` | Auth, the HTTP client to Rust, and the dispatch wrappers (`queries/_rust-dispatch.ts`). |
| `admin-operations-rust/crates/` | `api` (HTTP), `db` (queries), `domain`, `excel`, `pdf`. |
| `admin-operations-rust/migrations/` | The schema. One directory, applied by the Rust API. |
| `scripts/` | `up.sh`, `down.sh`, `rust.sh`, and database helpers. |
| `flake.nix` | The devShell, Nix builds of the images, and `pg-dev`. |
| `.github/workflows/` | CI, release and deploy. |

## Documentation

- [`docs/architecture.md`](docs/architecture.md) — system design, ownership,
  request path, decision log.
- [`docs/auth.md`](docs/auth.md) — end-user sign-in, roles, admin management.
- [`docs/internal-auth.md`](docs/internal-auth.md) — the signed protocol between
  SvelteKit and Rust.
- [`docs/excel-import.md`](docs/excel-import.md) — the spreadsheet import
  pipeline and its error rules.
- [`docs/TODO.md`](docs/TODO.md) — open cleanup items, in priority order.
- [`AGENTS.md`](AGENTS.md) — short orientation for AI coding sessions.
