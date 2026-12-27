#!/usr/bin/env bash
# Seed the local database with the companies and recipes that the orders
# import needs. Called by up.sh after the admin seed; it talks to the running
# Rust API over the same signed internal protocol SvelteKit uses.
#
#   1. Companies: preview the orders workbook; every "Company X not found"
#      message becomes POST /api/companies. A 409 (already exists) is fine.
#   2. Recipes: POST the normalised recipes workbook to
#      /api/recipe-imports/commit. It is an upsert, so re-running is safe.
#   3. Map: data-doctor pairs each orders recipe name with a recipe-sheet name
#      (whitespace/case, then close typos with identical digits) and writes
#      "<orders> - fixed.xlsx".
#   4. Report: preview the fixed workbook and list what still blocks
#      the orders import. This is reported, not treated as an error: some
#      recipes simply aren't in the recipe sheet yet.
#
# Orders are NOT imported here. An orders commit with any row error inserts
# nothing, so the orders file has to be clean first.
#
# Env:
#   DATA_DIR           default: <repo>/data
#   ORDERS_FILE        default: "WS 26 Master Prod Sheet Week 3 - June 8(1).xlsx"
#   RECIPES_FILE       default: "Recipes MoM - patched - normalized.xlsx"
#   API_URL            default: http://localhost:8080
#   INTERNAL_AUTH_SECRET, POSTGRES_* (exported by up.sh)

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DATA_DIR="${DATA_DIR:-$REPO_ROOT/data}"
ORDERS_FILE="${ORDERS_FILE:-WS 26 Master Prod Sheet Week 3 - June 8(1).xlsx}"
RECIPES_FILE="${RECIPES_FILE:-Recipes MoM - patched - normalized.xlsx}"
API_URL="${API_URL:-http://localhost:8080}"

ORDERS_PATH="$DATA_DIR/$ORDERS_FILE"
RECIPES_PATH="$DATA_DIR/$RECIPES_FILE"

log() { echo "seed-data: $*"; }
die() { echo "seed-data: $*" >&2; exit 1; }

[ -n "${INTERNAL_AUTH_SECRET:-}" ] || die "INTERNAL_AUTH_SECRET is not set (up.sh exports it)"
[ -f "$ORDERS_PATH" ] || die "missing $ORDERS_PATH"
[ -f "$RECIPES_PATH" ] || die "missing $RECIPES_PATH"

# Admin id to act as. Recipes and orders record created_by, which must be a
# real user row.
ADMIN_ID="$(psql -h "$REPO_ROOT/.nix-pg/sock" -p "${POSTGRES_PORT:-5432}" \
  -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-meals_dev}" -tAc \
  "select id from \"user\" where role = 'admin' order by \"createdAt\" limit 1" | tr -d '[:space:]')"
[ -n "$ADMIN_ID" ] || die "no admin user found; run the admin seed first"

# Signed call to the Rust API. Mirrors internalFetch in
# src/lib/server/api-client.ts: HMAC-SHA256 over user|role|company|ts|nonce.
# An empty company must be sent as "Header;" because curl drops "Header: ".
api() {
  local method="$1" path="$2"; shift 2
  local ts nonce payload sig
  ts="$(date +%s)"
  nonce="$(openssl rand -hex 16)"
  payload="$ADMIN_ID|admin||$ts|$nonce"
  sig="$(printf '%s' "$payload" | openssl dgst -sha256 -hmac "$INTERNAL_AUTH_SECRET" | awk '{print $NF}')"
  curl -sS -X "$method" "$API_URL$path" \
    -H "X-Internal-User: $ADMIN_ID" \
    -H "X-Internal-Role: admin" \
    -H "X-Internal-Company;" \
    -H "X-Internal-Timestamp: $ts" \
    -H "X-Internal-Nonce: $nonce" \
    -H "X-Internal-Auth: $sig" \
    "$@"
}

orders_preview() {
  api POST /api/import/preview -F "file=@$ORDERS_PATH"
}

# ── 1. Companies ─────────────────────────────────────────────────────────────
log "companies: reading $ORDERS_FILE"
COMPANIES="$(orders_preview | jq -r '.errors[].message | capture("^Company \"(?<n>.*)\" not found").n' 2>/dev/null | sort -u || true)"

created=0; existing=0
while IFS= read -r name; do
  [ -n "$name" ] || continue
  code="$(api POST /api/companies -H "Content-Type: application/json" \
    -d "$(jq -nc --arg n "$name" '{name: $n, active: true}')" \
    -o /dev/null -w '%{http_code}')"
  case "$code" in
    201) created=$((created + 1)) ;;
    409) existing=$((existing + 1)) ;;
    *)   die "creating company \"$name\" failed with HTTP $code" ;;
  esac
done <<< "$COMPANIES"
log "companies: $created created, $existing already present"

# ── 2. Recipes ───────────────────────────────────────────────────────────────
log "recipes: importing $RECIPES_FILE"
result="$(api POST /api/recipe-imports/commit -F "file=@$RECIPES_PATH" -w '\n%{http_code}')"
code="${result##*$'\n'}"
body="${result%$'\n'*}"
[ "$code" = 200 ] || die "recipe import failed with HTTP $code: $body"
log "recipes: $(echo "$body" | jq -c '{recipes_created, recipes_updated, ingredients_created, rows_processed}')"

# ── 3. Map the orders' recipe names onto the recipe sheet ────────────────────
# data-doctor writes "<stem> - fixed.xlsx": exact and whitespace/case matches are
# remapped, and so are close typos (same digits, edit distance within a limit).
# Each decision is printed. Names it can't match are left as they are.
log "orders: mapping recipe names with data-doctor"
(
  cd "$REPO_ROOT/admin-operations-rust"
  SQLX_OFFLINE=true cargo run -q --release -p excel --example data-doctor -- \
    map-orders-recipes "$ORDERS_PATH" "$RECIPES_PATH"
) | sed 's/^/  /' || die "data-doctor failed"
FIXED_PATH="$(dirname "$ORDERS_PATH")/$(basename "$ORDERS_FILE" .xlsx) - fixed.xlsx"
[ -f "$FIXED_PATH" ] || FIXED_PATH="$ORDERS_PATH"

# ── 4. Report what still blocks the orders import ───────────────────────────
# Checked against the database, so it reflects what's really there. Orders are
# not imported here: any row error means nothing is inserted.
remaining="$(api POST /api/import/preview -F "file=@$FIXED_PATH" | jq -r '.errors[].message | capture("^Recipe \"(?<n>.*)\" not found").n' 2>/dev/null | sort -u || true)"
if [ -n "$remaining" ]; then
  count="$(printf '%s\n' "$remaining" | wc -l | tr -d ' ')"
  log "orders still blocked by $count recipe name(s); fix these in the workbook or the recipe sheet:"
  printf '%s\n' "$remaining" | sed 's/^/  - /'
else
  log "orders: no missing companies or recipes; $(basename "$FIXED_PATH") is ready to import"
fi
