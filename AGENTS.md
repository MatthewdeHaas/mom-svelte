# AGENTS.md — admin-operations-svelte

Orientation for AI coding sessions. The reasoning lives in `docs/`, and
`docs/architecture.md` is the starting point. Don't duplicate its content here.

## Shape

- **SvelteKit** (`src/`) renders the UI, owns the Better Auth session, and
  forwards domain calls to Rust. It holds no domain logic.
- **Rust API** (`admin-operations-rust/`) owns every query, write, import and
  export, plus the schema in `migrations/`.
- One Postgres 18. Locally it runs from `flake.nix` as `pg-dev`. There is no
  Docker for local development.

## Working here

- The devShell (`nix develop`, or direnv with `use flake`) provides every tool.
  Don't install anything globally.
- Start the stack with `./scripts/up.sh`, then `pnpm dev`. See `README.md`.
- Migrations live in `admin-operations-rust/migrations/`. Add a new file
  instead of editing an applied one. An edit changes the checksum and breaks
  startup.
- `pnpm-lock.yaml` changes mean the pnpm store hash in `flake.nix`
  (`webDeps`) must be updated. Nix prints the new value on mismatch.

## Invariants

- **HMAC contract:** `src/lib/server/api-client.ts` and
  `admin-operations-rust/crates/api/src/auth.rs` change together, or every
  request returns 401. Spec: `docs/internal-auth.md`.
- **Admin role:** `user.role` is the only source of access. `ADMIN_EMAILS` is
  wording only.
- **Errors:** Rust masks `sqlx` and `anyhow` errors as `500 internal`. Detail
  goes to `tracing`, keyed by request id. SvelteKit throws
  `InternalApiError(status, code, message)`.
- **No SQL fallback:** `_rust-dispatch.ts` forwards every domain call. Don't
  add local SQL to SvelteKit. Auth tables are the exception.
- **Passwords:** Better Auth hashes. `api seed-admin` writes the same format,
  and its tests cover it. Don't add another hasher.
- **Release and deploy:** CI on PRs, Release on `main` (docs skipped), Deploy
  after a successful Release. Deploy pins `:<sha>`. CI check names are
  referenced by branch rules, so don't rename them.

## Checks

- SvelteKit: `pnpm check`, `pnpm test`, `pnpm test:e2e`
- Rust (from `admin-operations-rust/`): `cargo fmt --all --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` (needs a running Postgres via `DATABASE_URL`)
- Nix: `nix flake check --no-build`
