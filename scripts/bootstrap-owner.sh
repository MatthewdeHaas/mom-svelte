#!/usr/bin/env bash
# Set the owner login directly in a database: email and password. Idempotent.
# Running it again overwrites the password, and with --from it renames the
# existing owner. The API container needs no shell for this. The password is
# typed on this machine. Only its scrypt hash reaches the database, on psql
# stdin, never argv.
#
# Usage:
#   ./scripts/bootstrap-owner.sh <email>                  # create or update
#   ./scripts/bootstrap-owner.sh <new-email> --from <old-email>
#                                                         # rename, then set password
#
# Production, through the Railway CLI (it injects the Postgres service's vars):
#   railway run --service Postgres -- ./scripts/bootstrap-owner.sh owner@example.com
#
# Needs DATABASE_PUBLIC_URL (not the internal DATABASE_URL), plus psql and cargo on PATH
# (run inside `nix develop`).
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
die() { echo "bootstrap-owner: $*" >&2; exit 1; }

EMAIL="${1:-}"
FROM=""
if [ "${2:-}" = "--from" ]; then
  FROM="${3:-}"
  [ -n "$FROM" ] || die "--from needs the old email"
elif [ -n "${2:-}" ]; then
  die "unknown argument: $2 (usage: $0 <email> [--from <old-email>])"
fi

norm() { printf '%s' "$1" | tr '[:upper:]' '[:lower:]'; }
EMAIL="$(norm "$EMAIL")"
[ -n "$EMAIL" ] || die "usage: $0 <email> [--from <old-email>]"
# No quotes or whitespace: the emails go into psql variables.
plausible() { [[ "$1" =~ ^[^[:space:]\'\"@]+@[^[:space:]\'\"@]+\.[^[:space:]\'\"@]+$ ]]; }
plausible "$EMAIL" || die "not a plausible email: $EMAIL"
if [ -n "$FROM" ]; then
  FROM="$(norm "$FROM")"
  plausible "$FROM" || die "not a plausible email: $FROM"
fi

# Prefer the public URL. Railway's DATABASE_URL points at an internal host
# (*.railway.internal) that only resolves inside Railway, so it fails here.
DB="${DATABASE_PUBLIC_URL:-${DATABASE_URL:-}}"
[ -n "$DB" ] || die "set DATABASE_PUBLIC_URL (e.g. railway run --service Postgres -- $0 ...)"
case "$DB" in
  *.railway.internal*) die "that URL is internal to Railway and won't resolve from this machine. Use DATABASE_PUBLIC_URL." ;;
esac

# Check the connection before any prompt, so a failure doesn't make you retype the password.
psql -X -tA -v ON_ERROR_STOP=1 "$DB" -c 'SELECT 1' >/dev/null 2>&1 \
  || die "cannot connect to the database. Check DATABASE_PUBLIC_URL and that Postgres has public networking enabled."

count_user() {
  psql -X -tA -v ON_ERROR_STOP=1 "$DB" -c "SELECT count(*) FROM \"user\" WHERE email = '$1'"
}

if [ -n "$FROM" ]; then
  # Refuse ambiguity: the old row must exist, and the new email must be free.
  [ "$(count_user "$FROM")" = "1" ] || die "no user with email $FROM"
  [ "$(count_user "$EMAIL")" = "0" ] || die "$EMAIL already exists; refusing to merge accounts"
fi

# Prompts on the terminal (stderr); stdout is only the hash.
HASH="$(cd "$REPO_ROOT/admin-operations-rust" && cargo run -q -p api -- hash-password)" \
  || die "could not hash the password"
[[ "$HASH" =~ ^[0-9a-f]+:[0-9a-f]+$ ]] || die "unexpected hash output"

{
  printf "\\set email '%s'\n" "$EMAIL"
  printf "\\set from '%s'\n" "$FROM"
  printf "\\set hash '%s'\n" "$HASH"
  cat "$REPO_ROOT/scripts/bootstrap-owner.sql"
} | psql -X -v ON_ERROR_STOP=1 "$DB" >/dev/null

echo "bootstrap-owner: set owner $EMAIL${FROM:+ (renamed from $FROM)}"
