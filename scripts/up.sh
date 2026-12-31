#!/bin/bash
# Bring up the local dev stack.
#
# Two processes:
#   - Postgres  → pg-dev start  (Nix-managed Postgres 18; see flake.nix)
#   - Rust API  → nix develop + cargo run -p api  (host-side, backgrounded)
#
# SvelteKit stays on the host; run `pnpm dev` in another terminal.
# That lets you separate Vite's logs from the Rust API's logs — the
# stack is three windows: this one (Rust API tail), pnpm dev, and
# your editor.
#
# Why host-side for Rust: the Rust image is packaged by Nix and only
# runs in CI/prod. Locally the API runs from a Linux ELF at
# `target/release/api`). On a dev Mac, a local `cargo build` puts a
# Mach-O there and the container crashloops with `exec format error`.
# Running Rust via `nix develop` + `cargo run` uses the exact
# toolchain CI pins, no cross-arch binary ever enters the picture.
#
# Migrations: the Rust API runs `sqlx::migrate!` on its own startup
# (see admin-operations-rust/crates/api/src/main.rs). Nothing to do
# from this script.
#
# Admin login: `api seed-admin --reset-password` runs on every up.sh (idempotent).
# Credentials come from .env:
#   OWNER_EMAIL                  — the owner: seeded as admin, the only one who manages the team
#   ADMIN_INITIAL_PASSWORD       — their initial password (REQUIRED
#                                  for password login; if unset,
#                                  seed-admin creates the user row
#                                  but no credential account, and
#                                  you can't log in).
#
# Flags:
#   --fresh       Delete the local Postgres cluster before starting (destroys
#                 all local data). A fresh db gets migrations + the
#                 admin upsert.
#   --no-follow   Don't tail the Rust API log; return the terminal
#   --no-data     Skip every data seed.
#   --workbook-seed
#                 Seed companies and recipes from data/ (the old workbooks)
#                 instead of the production snapshot.
#   --snapshot-sql PATH
#                 Production snapshot, a Postgres SQL file (see
#                 docs/migration/snapshot-seed.md). Overrides SNAPSHOT_SQL in .env.
#                 Default seed: needs SNAPSHOT_SQL. It runs only while the
#                 database has no companies, so a plain re-run is a no-op.
#   -h | --help   Show this help.
#
# Examples:
#   ./scripts/up.sh                 # idempotent bring-up, tail Rust log
#   ./scripts/up.sh --fresh         # wipe db, migrate, seed admin + snapshot
#   ./scripts/up.sh --fresh --workbook-seed   # same, but from data/ workbooks
#   ./scripts/up.sh --no-follow     # bring up, return terminal

set -euo pipefail

FRESH=false
FOLLOW=true
NO_DATA=false
WORKBOOK_SEED=false
SNAPSHOT_SQL_ARG=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --fresh)     FRESH=true;  shift ;;
    --no-follow) FOLLOW=false; shift ;;
    --no-data)   NO_DATA=true; shift ;;
    --workbook-seed) WORKBOOK_SEED=true; shift ;;
    --snapshot-sql)   SNAPSHOT_SQL_ARG="${2:?--snapshot-sql needs a path}"; shift 2 ;;
    -h|--help)
      sed -n '2,50p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "Unknown flag: $1" >&2
      echo "Usage: $0 [--fresh] [--no-follow] [--no-data] [--workbook-seed] [--snapshot-sql PATH]" >&2
      exit 1
      ;;
  esac
done

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
RUST_LOG_PATH="$REPO_ROOT/admin-operations-rust/.rust-api.log"
RUST_PID_PATH="$REPO_ROOT/admin-operations-rust/.rust-api.pid"

# Don't `source .env` — some values contain shell metacharacters
# (angle-bracket email addresses, '!' in secrets, '$' in URLs) and
# bash will parse them as redirects/history/variable-expansion. The
# consumers that need .env already read it themselves:
#   - rust.sh --seed-admin — reads ADMIN_* exported above
# scripts/rust.sh only needs DATABASE_URL + INTERNAL_AUTH_SECRET, so
# extract those two directly without shell interpretation.
env_get() {
  grep -E "^${1}=" "$REPO_ROOT/.env" | tail -n1 | cut -d= -f2- || true
}
if [ -f "$REPO_ROOT/.env" ]; then
  POSTGRES_USER_V="$(env_get POSTGRES_USER)"
  POSTGRES_PASSWORD_V="$(env_get POSTGRES_PASSWORD)"
  POSTGRES_DB_V="$(env_get POSTGRES_DB)"
  INTERNAL_AUTH_SECRET_V="$(env_get INTERNAL_AUTH_SECRET)"
  # pg-dev reads these to pick the user, port and database it manages.
  export POSTGRES_USER="$POSTGRES_USER_V"
  export POSTGRES_DB="$POSTGRES_DB_V"
  export POSTGRES_PORT="$(env_get POSTGRES_PORT)"
  export POSTGRES_PORT="${POSTGRES_PORT:-5432}"
  export DATABASE_URL="postgresql://${POSTGRES_USER_V}:${POSTGRES_PASSWORD_V}@localhost:${POSTGRES_PORT}/${POSTGRES_DB_V}"
  export INTERNAL_AUTH_SECRET="$INTERNAL_AUTH_SECRET_V"
  export OWNER_EMAIL="$(env_get OWNER_EMAIL)"
  export ADMIN_INITIAL_PASSWORD="$(env_get ADMIN_INITIAL_PASSWORD)"
fi

# Snapshot path: flag beats .env. Expand a leading ~ (.env values aren't shell-expanded).
SNAPSHOT_SQL="${SNAPSHOT_SQL_ARG:-$(env_get SNAPSHOT_SQL)}"
SNAPSHOT_SQL="${SNAPSHOT_SQL/#\~/$HOME}"
if [ "$NO_DATA" = false ] && [ "$WORKBOOK_SEED" = false ]; then
  [ -n "$SNAPSHOT_SQL" ] || { echo "up.sh: no snapshot. Set SNAPSHOT_SQL in .env or pass --snapshot-sql PATH (or use --workbook-seed / --no-data)." >&2; exit 1; }
  [ -f "$SNAPSHOT_SQL" ] || { echo "up.sh: snapshot not found: $SNAPSHOT_SQL" >&2; exit 1; }
fi

if [ "$FRESH" = true ]; then
  echo "⚠️  --fresh: deleting the local Postgres cluster (pg-dev reset)..."
  pg-dev reset
fi

# ── Postgres (compose) ──────────────────────────────────────────────
echo "Starting Postgres (pg-dev)..."
# `pg-dev start` initialises the cluster on first run, starts it, waits
# until it accepts connections, and creates the database if missing.
pg-dev start

# Migrations first: the Rust API owns the schema (api migrate). The admin
# seed reads the `user` table, which does not exist on a fresh database.
echo "Running migrations (Rust: api migrate)..."
"$REPO_ROOT/scripts/rust.sh" --migrate

echo "Seeding admin (Rust: api seed-admin --reset-password)..."
# Dev-only: --reset-password re-applies ADMIN_INITIAL_PASSWORD on every start,
# as the old Node seed did. Production runs must not pass it.
"$REPO_ROOT/scripts/rust.sh" --seed-admin --reset-password

# ── Production snapshot (direct to the DB; the API isn't needed) ────
# Runs only while the database has no companies, so re-running up.sh
# without --fresh doesn't fail on existing data.
if [ "$NO_DATA" = false ] && [ "$WORKBOOK_SEED" = false ]; then
  companies="$(psql "$DATABASE_URL" -tAc 'select count(*) from company')"
  if [ "$companies" = "0" ]; then
    echo "Loading production snapshot: $SNAPSHOT_SQL"
    psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -q -f "$SNAPSHOT_SQL"
    "$REPO_ROOT/scripts/rust.sh" --seed-snapshot
  else
    echo "Database already has data; skipping snapshot seed (use --fresh to reload)."
  fi
fi

# ── Rust API (host-side, backgrounded) ──────────────────────────────
echo "Starting Rust API via nix develop (first run compiles — can take a few min)..."
"$REPO_ROOT/scripts/rust.sh" --background

# Poll :8080 until the API is reachable. nix+cargo first-run can take
# a while; be patient but bail if the pidfile'd process dies (startup
# error — bad env, port in use, migration failure).
echo "Waiting for Rust API on :8080 (log: $RUST_LOG_PATH)..."
RUST_PID="$(cat "$RUST_PID_PATH")"
tries=0
until curl -sf -o /dev/null "http://localhost:8080/healthz" 2>/dev/null; do
  if ! kill -0 "$RUST_PID" 2>/dev/null; then
    echo ""
    echo "❌ Rust API process died during startup. Last log lines:"
    echo "────────────────────────────────────────────────────────"
    tail -40 "$RUST_LOG_PATH" || true
    echo "────────────────────────────────────────────────────────"
    rm -f "$RUST_PID_PATH"
    exit 1
  fi
  sleep 2
  tries=$((tries + 1))
  if [ $((tries % 15)) -eq 0 ]; then
    echo "  still compiling/starting... (${tries}×2s elapsed; tail $RUST_LOG_PATH for progress)"
  fi
done

# ── Workbook seed (companies + recipes from data/, via the running API) ─
# Only with --workbook-seed. See scripts/seed-data.sh.
if [ "$WORKBOOK_SEED" = true ] && [ "$NO_DATA" = false ]; then
  if [ -d "$REPO_ROOT/data" ]; then
    echo "Seeding companies and recipes from data/..."
    "$REPO_ROOT/scripts/seed-data.sh"
  else
    echo "No data/ directory; skipping workbook seed."
  fi
fi

echo ""
echo "Local stack up:"
echo "  db       → 127.0.0.1:5432 (pg-dev)"
echo "  rust-api → :8080 (host, pid $RUST_PID)"
echo "  svelte   → run 'pnpm dev' in another terminal (:5173)"
echo ""
echo "Stop everything with: ./scripts/down.sh"
echo ""

if [ "$FOLLOW" = true ]; then
  echo "Tailing Rust API log (Ctrl-C to detach; API keeps running — use down.sh to stop)..."
  tail -f "$RUST_LOG_PATH"
fi
