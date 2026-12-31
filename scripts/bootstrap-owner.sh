#!/usr/bin/env bash
# Create (or, with --reset, change) the owner login directly in a database.
# Needs no shell in the API container. The password is typed on this machine
# and only its scrypt hash reaches the database. The hash goes to psql on
# stdin, not argv.
#
# Production, through the Railway CLI (it injects the service's variables):
#   railway run --service Postgres -- ./scripts/bootstrap-owner.sh owner@example.com
#   railway run --service Postgres -- ./scripts/bootstrap-owner.sh owner@example.com --reset
#
# Needs DATABASE_URL or DATABASE_PUBLIC_URL, plus psql and cargo on PATH
# (run inside `nix develop`). Idempotent: rerunning without --reset changes nothing.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
die() { echo "bootstrap-owner: $*" >&2; exit 1; }

EMAIL="${1:-}"
RESET=0
[ "${2:-}" = "--reset" ] && RESET=1
[ -n "$EMAIL" ] || die "usage: $0 <email> [--reset]"
EMAIL="$(printf '%s' "$EMAIL" | tr '[:upper:]' '[:lower:]')"
# No quotes or whitespace: the email is placed in a psql variable.
[[ "$EMAIL" =~ ^[^[:space:]\'\"@]+@[^[:space:]\'\"@]+\.[^[:space:]\'\"@]+$ ]] \
  || die "not a plausible email: $EMAIL"

DB="${DATABASE_URL:-${DATABASE_PUBLIC_URL:-}}"
[ -n "$DB" ] || die "set DATABASE_URL or DATABASE_PUBLIC_URL (e.g. railway run --service Postgres -- $0 ...)"

EXISTING="$(psql -X -tA -v ON_ERROR_STOP=1 "$DB" -c \
  "SELECT count(*) FROM account a JOIN \"user\" u ON u.id = a.\"userId\" WHERE u.email = '$EMAIL' AND a.\"providerId\" = 'credential'")"
if [ "$EXISTING" != "0" ] && [ "$RESET" = 0 ]; then
  echo "bootstrap-owner: $EMAIL already has a password; nothing changed. Pass --reset to replace it."
  exit 0
fi

# Prompts on the terminal (stderr); stdout is only the hash.
HASH="$(cd "$REPO_ROOT/admin-operations-rust" && cargo run -q -p api -- hash-password)" \
  || die "could not hash the password"
[[ "$HASH" =~ ^[0-9a-f]+:[0-9a-f]+$ ]] || die "unexpected hash output"

{
  printf "\\set email '%s'\n" "$EMAIL"
  printf "\\set hash '%s'\n" "$HASH"
  printf "\\set reset '%s'\n" "$RESET"
  cat "$REPO_ROOT/scripts/bootstrap-owner.sql"
} | psql -X -v ON_ERROR_STOP=1 "$DB" >/dev/null

echo "bootstrap-owner: done for $EMAIL (reset=$RESET)"
