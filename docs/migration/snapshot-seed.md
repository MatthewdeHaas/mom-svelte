# Snapshot seed

Operator-facing. Covers how the production snapshot is loaded into this
app, what was changed or dropped on the way, and how to run it.

The snapshot is a copy of the production database (SQLite) from the
previous app, the Flask app at `admin-operations-flask`. It is the most
recent data. Tool: `api seed-snapshot`
(`crates/api/src/snapshot_seed.rs`).

## Running it

The snapshot reaches the app as a Postgres SQL file. It creates a
`snapshot` schema, and `api seed-snapshot` maps it into the app's tables in
one transaction, then drops the schema in the same transaction. No SQLite
is involved at run time.

### 1. Generate the SQL file (once, from the copy taken off the droplet)

The source is the SQLite `prod.db` copy taken with SQLite's online backup.
The generator uses the `sqlite3` CLI, which is outside the devShell. The
output is plain `INSERT` statements with `quote()` literals. Keep the output
out of git; it contains customer data.

```bash
S=~/Downloads/legacy-prod/prod-snapshot.db
OUT=~/Downloads/legacy-prod/prod-snapshot.sql
emit() { local t=$1; shift; local expr="'INSERT INTO snapshot.$t VALUES('"; local sep=""; for c in "$@"; do expr+=" || '$sep' || quote($c)"; sep=","; done; expr+=" || ');'"; sqlite3 -batch -noheader -list "$S" "SELECT $expr FROM $t ORDER BY rowid;"; }
{ echo "BEGIN;"; cat <<'DDL'
DROP SCHEMA IF EXISTS snapshot CASCADE;
CREATE SCHEMA snapshot;
CREATE TABLE snapshot.company (id bigint PRIMARY KEY, name text NOT NULL);
CREATE TABLE snapshot.recipe (id bigint PRIMARY KEY, name text NOT NULL);
CREATE TABLE snapshot.ingredient (id bigint PRIMARY KEY, name text NOT NULL);
CREATE TABLE snapshot.recipe_ingredient (recipe_id bigint NOT NULL, ingredient_id bigint NOT NULL, amount double precision NOT NULL, unit text NOT NULL);
CREATE TABLE snapshot.week (id bigint PRIMARY KEY);
CREATE TABLE snapshot.orders (id bigint PRIMARY KEY, week_id bigint, company_id bigint, recipe_id bigint, serving_date text, shipment_date text, meal_type text, day bigint, quantity_ordered double precision, portion_multiplier double precision, client_note text, frozen bigint, chilled bigint);
DDL
emit company id name; emit recipe id name; emit ingredient id name
emit recipe_ingredient recipe_id ingredient_id amount unit
emit week id
emit orders id week_id company_id recipe_id serving_date shipment_date meal_type day quantity_ordered portion_multiplier client_note frozen chilled
echo "COMMIT;"; } > "$OUT"
```

Check the counts against the source: `company` 22, `recipe` 482,
`ingredient` 301, `recipe_ingredient` 4205, `week` 1, `orders` 410.

### 2. Load and seed locally

Set `SNAPSHOT_SQL` in `.env` (gitignored), or pass `--snapshot-sql PATH`:

```bash
./scripts/up.sh --fresh                                  # reset, migrate, admin, load + seed snapshot
./scripts/up.sh --fresh --snapshot-sql ~/path/snap.sql   # explicit file
./scripts/up.sh --fresh --workbook-seed                  # old data/ workbooks instead
./scripts/up.sh --fresh --no-data                        # no data at all
```

A plain `./scripts/up.sh` loads the snapshot only while the database has no
companies. A re-run is a no-op on existing data.

### 3. Load into production (manual)

```bash
psql "$PROD_DATABASE_URL" -v ON_ERROR_STOP=1 -f ~/Downloads/legacy-prod/prod-snapshot.sql
cargo run -p api -- seed-snapshot --dry-run   # DATABASE_URL pointed at prod: counts, rollback
cargo run -p api -- seed-snapshot             # commit; drops the snapshot schema
```

`seed-snapshot` refuses to run if the target already holds any company,
recipe, ingredient, or order. Reset the database first. Run `api migrate`
first on a new database. If the `snapshot` schema is missing, the command
says which file to load.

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
