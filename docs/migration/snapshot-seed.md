# Snapshot seed

Operator-facing. Covers how the production snapshot is loaded into this
app, what was changed or dropped on the way, and how to run it.

The snapshot is a copy of the production database (SQLite) from the
previous app, the Flask app at `admin-operations-flask`. It is the most
recent data. Tool: `api seed-snapshot`
(`crates/api/src/snapshot_seed.rs`).

## Running it

Locally, `up.sh` runs it by default. Point `SNAPSHOT_DB` at the file in
`.env` (gitignored), or pass the path to the script:

```bash
./scripts/up.sh --fresh                                 # reset, migrate, seed admin + snapshot
./scripts/up.sh --fresh --snapshot-db ~/path/prod.db    # same, explicit path
./scripts/up.sh --fresh --workbook-seed                 # old data/ workbooks instead
./scripts/up.sh --fresh --no-data                       # no data at all
```

A plain `./scripts/up.sh` only seeds while the database has no companies.
A re-run is a no-op on existing data.

The command itself, for a one-off run:

```bash
# Preview: maps and inserts inside a transaction, prints counts and notes, rolls back.
cargo run -p api -- seed-snapshot --snapshot /path/to/prod.db --dry-run

# Load: same run, committed.
cargo run -p api -- seed-snapshot --snapshot /path/to/prod.db
```

It refuses to run if the target already holds any company, recipe,
ingredient, or order. Reset the database first. Run `api migrate` first on
a new database.

## What is loaded

| Snapshot | This app | Notes |
|---|---|---|
| `company` (22) | `company` (22) | Trimmed. All set active. |
| `recipe` (482) | `recipe` (475) | See merges below. |
| `ingredient` (301) | `ingredient` (298) | See merges below. |
| `recipe_ingredient` (4205) | `recipe_ingredient` (2566) | See drops below. |
| `orders` (410) | `order` (199) | Only rows whose week and recipe still exist. |
| `week` (1) | — | No equivalent table. The week title is not kept. |
| `users` (2) | — | Accounts are handled by Better Auth. |

## Mapping decisions

Each decision below is also printed as a note on every run.

- **Duplicate names.** The snapshot has recipes and ingredients whose names
  differ only by whitespace (e.g. `apple` and `apple `). The target name is
  unique, so each set becomes one row. For recipes, the snapshot id with the
  most current-week orders is kept. Ties go to the clean name, then the lower id.
- **Ingredient lines on merged recipes.** Lines are unioned. When two lines
  point at the same ingredient, the kept recipe's line wins, and the dropped
  one is listed.
- **Orphaned rows dropped.** 1630 recipe lines and 211 orders point at
  recipes or weeks that no longer exist in the snapshot. Their names can't be
  recovered, so they are not loaded. All 211 orders belong to a week that
  was deleted before the snapshot was taken.
- **Zero amount.** One recipe line has amount 0 and is skipped (the target
  requires amount > 0).
- **Blank or placeholder units.** 16 loaded lines have a blank unit, or
  the placeholder `unit`. They are stored as an empty string. The Excel
  importer rejects blank units, so these lines need a real unit before they
  are used in an import.
- **Meal categories.** Matched case- and whitespace-insensitively to the
  canonical list. `Lunch ` becomes `Lunch`; `Lunch  R` becomes `Lunch R`.
- **Rounding.** Recipe amounts go to 3 decimal places (3 values changed).
  Portions go to 2 decimal places (1 value changed; `0.0833` became `0.08`).
- **Order defaults.** `order_source = excel_import`, `status = pending`,
  `recurring = false`, `created_by` empty. The snapshot's `client_note`
  becomes `client`.

## Open decisions for the customer

- **Conflicting duplicate lines.** These are in the snapshot data and were
  dropped, not summed:
  - `egg salad`: hard-boiled egg 80 g (dropped) vs 50 g (kept). Both lines
    came from whitespace-variant ingredient names.
  - `white fish pasta bake pesto`: pasta penne 78 g (dropped) vs 60 g (kept).
  - `seasoned diced chicken in veg broth`: vegetarian broth 20 ml (dropped)
    vs 20 g (kept).
  If the two amounts should be added together, change this before the
  production load.
- **Case-only company duplicates.** `SLEC` and `SLec` are both loaded, as are
  `Northhumberland` and `Northumberland`. The current importer matches names
  case-insensitively, so a file that says `slec` is ambiguous until these
  are merged.
- **Recipes without ingredients.** 169 recipes have no ingredient lines.
  28 of them are used in the current week's orders, so those orders have no
  ingredients to shop or pack against until the lines are entered.
