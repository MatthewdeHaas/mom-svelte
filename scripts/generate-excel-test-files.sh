#!/bin/bash
set -e

pnpm exec tsx src/lib/excel/generate-fixtures.ts
