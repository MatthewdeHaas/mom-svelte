#!/usr/bin/env bash
# Fails when src/lib/generated is stale, i.e. a fresh generation differs
# from what is checked in. Generates into a scratch directory inside the
# repo (so prettier picks up the repo config) and leaves the tree alone.
set -euo pipefail

cd "$(dirname "$0")/.."
scratch=".gen-types-check"
trap 'rm -rf "$scratch"' EXIT

bash scripts/gen-types.sh "$scratch"
if ! diff -r src/lib/generated "$scratch" >/dev/null; then
  echo "src/lib/generated is stale. Run 'pnpm types:gen' and commit the result." >&2
  diff -r src/lib/generated "$scratch" | head -40 >&2 || true
  exit 1
fi
echo "src/lib/generated is up to date."
