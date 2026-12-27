#!/usr/bin/env bash
# Regenerate TypeScript bindings from the Rust API into src/lib/generated
# (or into the directory given as $1). ts-rs writes from the
# `export_bindings_*` tests; the output directory is TS_RS_EXPORT_DIR.
# The output is not prettier-formatted (prettier ignores that directory),
# so `cargo test` and this script produce identical bytes.
set -euo pipefail

cd "$(dirname "$0")/.."
out="${1:-src/lib/generated}"
mkdir -p "$out"
out_abs="$(cd "$out" && pwd)"
rm -rf "$out_abs"
mkdir -p "$out_abs"

if ! log=$(TS_RS_EXPORT_DIR="$out_abs" \
  cargo test --manifest-path admin-operations-rust/Cargo.toml \
  -p db -p api export_bindings 2>&1); then
  printf '%s\n' "$log" >&2
  exit 1
fi
