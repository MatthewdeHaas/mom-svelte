# Legacy seed

Operator-facing. Covers how the legacy Flask app's data is loaded into this
app, what was changed or dropped on the way, and how to run it.

Source: a snapshot of the legacy `prod.db` (SQLite) taken from the droplet
with SQLite's online backup. Tool: `api seed-legacy` (`crates/api/src/legacy_seed.rs`).

## Running it

```bash
# Preview: maps and inserts inside a transaction, prints counts and notes, rolls back.
cargo run -p api -- seed-legacy --sqlite /path/to/prod-snapshot.db --dry-run

# Load: same run, committed.
cargo run -p api -- seed-legacy --sqlite /path/to/prod-snapshot.db
```

It refuses to run if the target already holds any company, recipe,
ingredient, or order. Reset the database first. Locally, `./scripts/up.sh
--fresh --no-data` does that. Run `api migrate` first on a new database.

## What is loaded

| Legacy | This app | Notes |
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

- **Duplicate names.** Legacy has recipes and ingredients whose names
  differ only by whitespace (e.g. `apple` and `apple `). The target name is
  unique, so each set becomes one row. For recipes, the legacy id with the
  most current-week orders is kept. Ties go to the clean name, then the lower id.
- **Ingredient lines on merged recipes.** Lines are unioned. When two lines
  point at the same ingredient, the kept recipe's line wins, and the dropped
  one is listed.
- **Orphaned rows dropped.** 1630 recipe lines and 211 orders point at
  recipes or weeks that no longer exist in the legacy database. Their names
  can't be recovered, so they are not loaded. All 211 orders belong to a
  week that was deleted in the legacy app.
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
  `recurring = false`, `created_by` empty. The legacy `client_note` becomes
  `client`.

## Open decisions for the customer

- **Conflicting duplicate lines.** These are in the legacy data and were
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
