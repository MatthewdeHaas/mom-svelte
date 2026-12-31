# AGENTS.md — admin-operations-svelte

Orientation for AI coding sessions. The reasoning lives in `docs/`, and
`docs/architecture.md` is the starting point. Don't duplicate its content here.
Active multi-session work has its own brief: see [Migration](#migration).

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

## Working rules

These apply to every session. They come from how this repo has been worked on.

**Shared checkout.** The owner often has uncommitted edits in the main
working tree (`docs/TODO.md`, deleted files), and switches between branches
while PRs are open. Never commit, discard, stash or switch away from another
person's changes. Do feature work on a branch in this checkout, not in a
`git worktree`:

```sh
git fetch origin
git switch -c <branch> origin/main
# ... commit and push there ...
git push -u origin <branch>
gh pr create --base main --head <branch>   # from this repo, not /tmp
git switch main
```

If the checkout has someone else's uncommitted edits, don't switch. Build the
commit without touching the working tree (a temporary index plus
`git commit-tree`), then push it to the branch.

**Git and PRs.**
- One PR per change. If a change depends on an open PR, base it on that
  PR's branch and say so in the PR body. Retarget to `main` after the parent
  merges.
- Never merge. Stop once the PR is open and report its number.
- Force-push only with `--force-with-lease=<branch>:<sha>`, and never over
  commits you didn't make. A rejected push means someone else has moved the
  branch. Fetch and check before deciding anything.
- Before a PR: `cargo fmt --all --check`, `cargo clippy --workspace
  --all-targets -- -D warnings`, `pnpm check`, and `pnpm test:e2e` for UI
  changes. Show the output.

**Data and secrets.**
- `data/` (client workbooks) and `.env` are gitignored and must stay that way.
  Never commit them, and never paste their contents into a PR or a chat.
- Read secrets into shell variables (`set -a; . ./.env; set +a`). Don't echo
  them, and don't put them in a command line where they end up in history.
- Database dumps go in `~/Backups/`, outside the repo.
- The dev database is disposable. `echo yes | ./scripts/up.sh --fresh
  --no-follow` rebuilds it. Production data is never touched from a dev
  session, with one exception: `scripts/bootstrap-owner.sh`, which sets the
  owner login through the Railway CLI. It sends only a scrypt hash, and only
  to the owner row. Any other production write still needs the owner's
  explicit approval.

**Decisions.**
- Explain what you found and what you propose before editing. Ask before any
  design or data decision: mapping rules, what to drop, thresholds, guards.
- Don't touch CI, release, deploy or Railway configuration unless asked.
- Keep changes small and verifiable. If you find something unrelated, note
  it in the PR body rather than fixing it.

**Commands that bite.**
- `curl` drops a header whose value is empty. Send an empty
  `X-Internal-Company` as `-H "X-Internal-Company;"`.
- Nix devShell tools (`psql`, `cargo`, `jq`) aren't on a bare shell's PATH.
  Use `nix develop --command ...`.
- Rust examples in `admin-operations-rust/crates/excel/examples/` build with
  `cargo run -p excel --example <name>`. Run `cargo check --all-targets` after
  touching them.

## Migration

The active migration work is in [`docs/migration/legacy-import.md`](docs/migration/legacy-import.md).
Read that file before starting any migration session. It holds the import
rules that have already been worked out, the open decisions, and the status
of each step.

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
- **Passwords:** Better Auth hashes. `api seed-owner` writes the same format,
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
