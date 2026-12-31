| `OWNER_EMAIL` (env), password (stdin) | `seed-owner` | password |# Architecture

This is the reference for how the system is built and why. It describes
the current state and the decisions behind it. It is not a runbook: how
to start the stack is in `README.md`, and the scripts and CLIs print their
own `--help`. Read the code for exact behaviour. The files named here are
where to look.

Related specs:

- `docs/auth.md` — end-user login, roles, admin management.
- `docs/internal-auth.md` — the HMAC protocol between SvelteKit and Rust.
- `docs/excel-import.md` — the spreadsheet import pipeline.
- `docs/TODO.md` — open application-level cleanup, in priority order.

---

## 1. System overview

Two application processes and one database.

```
 browser
    │  HTTPS
    ▼
 SvelteKit (Node)  ── UI, SSR, Better Auth session, BFF
    │  HTTP, HMAC-signed (X-Internal-* headers), private network
    ▼
 Rust API (axum)   ── every domain query, write, export, import
    │  sqlx
    ▼
 PostgreSQL 18     ── one database, shared by both processes
                      (SvelteKit's pg pool is used for Better Auth tables
                       and the health probes only)
```

- **Production:** two Railway services plus Railway's managed Postgres
  18. The Rust service is private. Both app images are built by Nix and
  pulled from GHCR by SHA.
- **Local:** Postgres 18 from the flake (`pg-dev`), the Rust API via
  `cargo run` in the flake devShell, SvelteKit via `pnpm dev`. No Docker.

**Standing rule:** business logic lives in Rust. The TypeScript side
renders UI, handles the browser session, and forwards requests. The
documented exception is Better Auth's own tables (see §4).

## 2. Ownership

| Concern | Owner | Where |
|---|---|---|
| Pages, forms, SSR | SvelteKit | `src/routes/` |
| Browser session, passwords, magic links | Better Auth (Node) | `src/lib/server/auth.ts` |
| Domain queries, writes, validation | Rust | `admin-operations-rust/crates/api`, `crates/db` |
| Schema and migrations | Rust | `admin-operations-rust/migrations/` |
| Excel/PDF import and export | Rust | `crates/excel`, `crates/pdf` |
| Transport between the two | HMAC protocol | `src/lib/server/api-client.ts`, `crates/api/src/auth.rs` |
| Container images | Nix | `flake.nix` outputs |
| Deploy and publish | GitHub Actions | `.github/workflows/` |

Layout of the Rust workspace (`admin-operations-rust/`):

- `domain` — shared types (roles, errors, auth context). No I/O.
- `db` — the pool, `sqlx::migrate!`, query modules under `db/src/queries/`.
- `excel` — `calamine` import, `rust_xlsxwriter` export, determinism.
- `pdf` — packing slips (`printpdf`), determinism.
- `api` — axum router (`lib.rs`), handlers, HMAC middleware, `main.rs`.
  Subcommands: `api` (serve), `api migrate`, `api seed-owner`.

## 3. A request, end to end

Example: an admin opens the orders page.

1. `src/hooks.server.ts` mints or echoes `X-Request-Id`, resolves the Better
   Auth session into `locals.user`, and logs the request with pino.
2. `src/routes/admin/orders/+page.server.ts` `load` calls `callerFromLocals`
   to build `{ userId, role, companyId }`.
3. A wrapper in `src/lib/server/queries/_rust-dispatch.ts` calls
   `internalFetch` in `src/lib/server/api-client.ts`, which adds the six
   `X-Internal-*` headers and forwards `X-Request-Id`.
4. Rust: `crates/api/src/lib.rs` routes the request under `/api`. The HMAC
   middleware in `crates/api/src/auth.rs` verifies it and puts an
   `AuthCtx` in request extensions.
5. The handler in `crates/api/src/orders.rs` checks the role and calls a
   function in `crates/db/src/queries/orders.rs`, which runs sqlx against
   the pool.
6. Errors go back up the same path. See §6.

There is no SQL fallback. `_rust-dispatch.ts` is the only place that knows
which Rust endpoints exist on the SvelteKit side.

## 4. Data and migrations

**Schema ownership.** Rust is the only migrator. The migrations are in
`admin-operations-rust/migrations/` (24 files at the time of writing).
`sqlx::migrate!` embeds them at compile time, so they must live inside the
crate tree. The Node migrator and its separate ledger were removed after
the two ledgers drifted in production and the Rust API crashed on boot.

- `api` runs migrations at startup, before it serves.
- `api migrate` runs them and exits. Local tooling uses this.
- Ledger: `_sqlx_migrations`. Migrations are idempotent in practice, and
  an edit to an applied migration changes its checksum and breaks startup.
  Add a new file instead.

**SvelteKit's database access.** The SvelteKit pg pool is used for:

- Better Auth's own tables: `user`, `session`, `account`, `verification`.
- `/healthz` and `/healthz/deep` (`SELECT 1`).
- One raw read in `src/lib/server/auth.ts`, the magic-link gate
  (`SELECT role FROM "user"`). It's an auth-owned table, so it's an accepted
  exception to the Rust-only rule.

Moving Better Auth into Rust is a separate, large decision (§9).

**Dev-data seeding.** Removed. The old Node seeds (`seed-dev`, `backfill`,
`seed-prices`) couldn't run after the SvelteKit `$env` change, and their
data had drifted from the schema. A fresh dev database contains only the
admin. A Rust dev-data command is an open option.

## 5. Admin access

Three paths, all in code:

- **Bootstrap** — `api seed-owner` (`crates/api/src/seed_owner.rs`). Creates
  the user in `OWNER_EMAIL` and sets its credential password. The password is
  read from stdin (a hidden prompt on a terminal), never from an env var. Passwords are hashed in Better Auth's scrypt format,
  so Node verifies them. An existing password is left alone unless
  `--reset-password` is passed. It is not run at container start.
- **Team management** — `/admin/team` (`src/routes/admin/team/`), backed by
  `/api/admins` (`crates/api/src/admins.rs`). Only the owner (the account
  whose email is `OWNER_EMAIL`) can add or remove admins. Adding creates a
  login with a generated password, shown once. Other admins are operators:
  full access except the team page. The owner can't remove themselves or the
  last admin.
- **Self-service** — `/admin/account`, a change-password form that calls
  Better Auth's `changePassword` and then revokes other sessions.

The role is the `user.role` column and nothing else. `OWNER_EMAIL` only
changes wording in emails. Access checks use `locals.user.role` in
SvelteKit and `AuthCtx.role` in Rust.

## 6. Errors and observability

- **Rust:** `ApiError` (`crates/api/src/error.rs`) maps `DomainError` to
  400/403/404/409 with `{ error, message }`. `sqlx` and `anyhow` errors
  become `500 { "error": "internal", "message": "internal error" }`. The
  detail is logged with `tracing`, keyed by request id. Details are never
  sent to the client.
- **SvelteKit:** `internalFetch` throws `InternalApiError(status, code,
  message)`. Form actions turn those into `fail(status, …)`.
- **Logs:** both services write JSON to stdout. Rust filters with
  `RUST_LOG` (default `info,sqlx::query=warn`). Pino redacts `/auth/*`
  paths in `src/hooks.server.ts`.
- **Request ids** join the two logs. Find one in the response header
  `x-request-id` and search both.

### Debugging checkpoints

Work through these in order when a request fails:

1. **Browser → SvelteKit:** does the `locals.user` exist? A missing session
   is a redirect to `/login`, not a 500.
2. **SvelteKit → Rust:** is `RUST_API_URL` set? Does `internalFetch` log the
   request id? Compare `X-Internal-Timestamp` with the clock on both sides.
3. **Rust auth:** a `401` with no body means the HMAC check failed. The
   reason is logged at `warn` in `auth.rs`. The usual causes are a
   mismatched `INTERNAL_AUTH_SECRET` or a clock skew over 60 seconds.
4. **Rust handler:** a `500 internal` means the detail is in the Rust log
   under the same request id.
5. **Database:** check `_sqlx_migrations` if a query fails on a missing
   column or table. `pg-dev psql` connects to the local database.

## 7. Packaging, CI and release

**Nix outputs** (`flake.nix`):

| Output | What it is |
|---|---|
| `packages.api` | The Rust API, dynamically linked. Used for local work and `nix build`. |
| `packages.api-static` | Static musl build of `api` (x86_64-linux). |
| `packages.api-image` | Layered OCI image around `api-static`, with cacert, port 8080, user 1000. |
| `packages.web` | SvelteKit build with the pnpm store from `fetchPnpmDeps`. Build-time SSR placeholders only. |
| `packages.web-image` | Layered OCI image: Node 26, cacert, the app under `/app`. No pnpm in it. |
| `packages.pgCtl` / `apps.pg` | The `pg-dev` Postgres 18 lifecycle command. |
| `devShells.default` | Rust, Node 26, pnpm 10, sqlx-cli, psql, cargo-nextest, and `pg-dev`. |

Notes:

- The pnpm store hash in `flake.nix` must be updated when `pnpm-lock.yaml`
  changes. Nix fails with a hash mismatch and prints the new value.
- The Rust image is built inside `nix build`. CI does not run cargo or
  docker build for it.

**CI** (`.github/workflows/ci.yaml`, on pull requests to `main`). Jobs that
gate merges:

- `ci` — typecheck, tests, lint.
- `rust-ci` — fmt, clippy with `-D warnings`, sqlx, tests against a Postgres 18
  service container.
- `build-api` — builds `api-static` and uploads it as the `rust-api-binary`
  artifact for the e2e job.
- `rust-unit` — pure unit tests without a database.
- `e2e` — Playwright, on `ubuntu-24.04`. Playwright 1.60 doesn't support
  Ubuntu 26.04 for `install --with-deps`.

The five check names above are referenced by branch rulesets. Don't rename
them without updating the rulesets. A `path-gate` composite action lets
jobs short-circuit on irrelevant diffs and still report success.

**Release** (`release.yaml`, on push to `main`, ignoring `docs/**` and
`**.md`). Builds `api-image` and `web-image` with Nix, loads them into
Docker, and pushes `:latest` and `:<sha>` to
`ghcr.io/matthewdehaas/mom-rust-api` and `ghcr.io/matthewdehaas/mom-svelte`.
The `:<sha>` tags are immutable, so every deploy can name the exact image it
runs. Old untagged versions are pruned.

**Deploy** (`deploy.yaml`). Runs when Release completes successfully on
`main`, or by hand:

- Pins each Railway service to `:<sha>` via GraphQL with `RAILWAY_TOKEN`.
  No Railway CLI is involved.
- Checks that the manifest exists in GHCR before changing anything. A
  missing tag would leave a service unable to start a container.
- Manual dispatch with no input deploys the newest successful Release on
  `main`. `image_sha` pins any published SHA, which is how you roll back.
- Waits for `/healthz/deep` on the SvelteKit service.

Railway pulls the image; nothing is built on Railway. Railway's health
probe targets `/healthz`, not `/healthz/deep`, so a Rust outage doesn't
restart the web service.

## 8. Local development

- **Postgres 18:** `pg-dev` (`flake.nix`). It initialises a cluster on first
  start, listens on `127.0.0.1:${POSTGRES_PORT:-5432}` with trust auth,
  and keeps its state in `.nix-pg/` (gitignored).
- **Rust API:** `scripts/rust.sh`, which runs `cargo run` in the devShell.
  It listens on `:8080`.
- **SvelteKit:** `pnpm dev` on `:5173`.
- **TypeScript types:** `pnpm types:gen` regenerates `src/lib/generated` from the Rust structs (ts-rs). `pnpm types:check` fails if the checked-in output is stale. `cargo test --workspace` also rewrites that directory, so commit the result.
- **Orchestration:** `scripts/up.sh` starts Postgres, runs migrations, seeds
  the admin, and starts the API. `scripts/down.sh` stops the API and
  Postgres. Both have `--help`.
- **Test stack:** Playwright starts its own SvelteKit on `:5174` and the
  Rust API on `:8081`, so it never collides with the dev stack.

Why Rust runs on the host: the Nix image contains a Linux ELF. A plain
`cargo build` on macOS produces a Mach-O that a container can't execute.
Running cargo in the devShell gives the same toolchain as CI, with no
cross-compile.

## 9. Configuration

Only the variables below matter. The full list with defaults is in
`.env.example`.

| Variable | Used by | Secret | Notes |
|---|---|---|---|
| `DATABASE_URL` | Rust | yes | Built by `up.sh` for local use. |
| `POSTGRES_USER`, `POSTGRES_PASSWORD`, `POSTGRES_DB`, `POSTGRES_HOST`, `POSTGRES_PORT` | SvelteKit pool, `pg-dev` | password | `pg-dev` reads user, port and database. |
| `INTERNAL_AUTH_SECRET` | both | yes | At least 32 bytes. Must match on both sides. |
| `RUST_API_URL` | SvelteKit | no | `http://localhost:8080` locally, private hostname in prod. |
| `BETTER_AUTH_SECRET`, `BETTER_AUTH_URL` | SvelteKit | secret | Session signing and public base URL. |
| `OWNER_EMAIL` (env), password (stdin) | `seed-owner` | password | Password must be at least 10 characters. Never an env var. |
| `RESEND_API_KEY`, `EMAIL_FROM` | SvelteKit | key | Needed for magic-link email. |
| `PORT`, `RUST_LOG`, `DATABASE_MAX_CONNECTIONS` | Rust | no | Defaults: 8080, `info,sqlx::query=warn`, 10. |

**Secrets.** Production values live in Railway, per service. A value on
`mom-svelte` is not visible to `Rust-API`. GitHub holds only
`RAILWAY_TOKEN`. There is no secrets vault. One deployer and about ten
secrets didn't justify another moving part that could fail silently.
Revisit that if the team or the service count grows.

## 10. Decision log

Newest first. Commit and PR numbers are where the change landed.

| Decision | Why | Consequence |
|---|---|---|
| TypeScript wire types generated from Rust with ts-rs (`src/lib/generated`) | Hand-written `types.ts` drifted from the Rust structs; a rename compiled and failed only at runtime. ts-rs derives from the structs themselves, so no separate spec or endpoint annotations are needed. | `pnpm types:gen` and `pnpm types:check`. Orders and recipes first; `types.ts` narrows enums and keeps `Date` app-side. |
| Local Postgres runs from the flake (`pg-dev`), no Docker for local dev (#29) | One toolchain for everything; the Docker dependency was the last one. | `.nix-pg/` holds state. Reset with `pg-dev reset`. |
| Admin management in the app; no CLI for admin creation (#27) | Prod admin changes shouldn't need a Railway CLI or database credentials on a laptop. | `/admin/team` and `/api/admins`. The last admin can't be removed. |
| Admin seeding moves to Rust with Better Auth's hash format (#26) | Removes the Node seed, which skipped the password policy and needed `$env`. | `seed_owner.rs` must stay byte-compatible with Better Auth. Tests cover this. |
| Change-password page uses Better Auth's `changePassword` (#28) | The policy (length, current-password check) stays in one place. | Other sessions are revoked after the change. |
| Node dev-data seeds removed (#27) | They couldn't run, and their data had drifted from the schema. | A fresh dev database contains only the admin. |
| Admin role is `user.role` only; `OWNER_EMAIL` affects email wording only | One source of truth for access. | Changing `OWNER_EMAIL` doesn't grant access. |
| Deploy pins to `:<sha>` and checks the manifest first (#20) | Deploy-only commits had no image, and Railway pointed at a missing tag. | Rollback is `image_sha`. |
| Manual deploy defaults to the latest successful Release (#22) | Docs-only commits don't publish images. | A bare manual deploy redeploys the last published release, not HEAD. |
| Release skips `docs/**` and `**.md` | Saves CI time and avoids pointless redeploys. | Merging only docs doesn't deploy. |
| Railway CLI removed; deploy uses GraphQL only (#19) | The CLI was installed but never called. | Nothing needs `railway` on a laptop. |
| Nix builds all images; CI loads and pushes them (#18, #23, #24) | Same artifact locally and in CI. No Dockerfile drift. | Images are built on Linux runners only. `Dockerfile.prod` and the Debian Dockerfile are deleted. |
| Node 26 everywhere, pnpm 10 from nixpkgs (#18) | One version across dev, CI and runtime. Corepack is gone in Node 25+, so pnpm is pinned via `fetchPnpmDeps`. | The pnpm store hash must be updated with the lockfile. |
| Free-disk-space steps removed from CI (#24) | They cost minutes per job, and the Nix builds fit without them. | If `rust-ci` or `build-api` run out of disk, re-add the step to that job only. |
| E2E pinned to `ubuntu-24.04` (#18) | Playwright 1.60 doesn't support Ubuntu 26.04. | Revisit when Playwright adds support. |
| Migrations owned by Rust only; one directory, embedded at compile time (#6) | Two ledgers drifted and crashed prod. | Migrations must be in the crate tree. |
| HMAC internal auth with a 60s window and a nonce cache (initial scaffold) | The Rust service is private, but defence in depth is cheap. | Every change to the payload format must be made on both sides. |
| SvelteKit stays the auth boundary; Better Auth stays in Node | Better Auth is a Node library, and moving auth would be a large project. | SvelteKit keeps a database pool. |
| No SQL fallback; the flag system is removed (#18) | The flags only gated a path that no longer exists. | `_rust-dispatch.ts` has no local SQL. |

## 11. Known limits and open decisions

- **Rate limits are in-memory.** The login throttle (5 failures per email in
  15 minutes) and the magic-link limit reset on restart. Fine for one
  instance.
- **The nonce cache is per process.** Two Rust replicas would let a request
  replay within the 60-second window on the other replica. Keep one replica,
  or move the cache to shared storage before scaling out.
- **Last-admin check is not transactional.** Two concurrent removals could
  both pass. Acceptable for a team this size.
- **Admin creation in production has no bootstrap path yet.** Use `/admin/team`
  from an existing admin. The first production admin already exists.
- **Better Auth still lives in Node.** Moving it into Rust would remove
  SvelteKit's database access. Decide that deliberately, not as cleanup.
- **Dev data is not seeded.** If a sample dataset is needed again, build it as
  a Rust subcommand next to `seed-owner`.
- **Historical records.** Migration `006_pricing.sql` mentions the removed
  `seed-prices.ts` in a SQL comment. It isn't edited, because changing a
  migration changes its checksum.
</content>
