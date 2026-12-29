# Legacy data import

Living brief for moving data from the previous application into this one.
Update it at the end of each PR that changes the import path. Keep it short.
Things that are settled go in the "Decided" list. Things still open go in
"Open". Don't copy code here; link to the file.

## Status

| Step | State | Where |
|---|---|---|
| Admin bootstrap | done | `api seed-admin` (`crates/api/src/seed_admin.rs`) |
| Companies from the orders workbook | done | `scripts/seed-data.sh` |
| Recipes from the normalised recipes workbook | done | `scripts/seed-data.sh` |
| Recipe-name mapping for orders | done | `data-doctor map-orders-recipes` |
| Orders import | blocked, see Open | not in the seed yet |
| Legacy application data | not started | see "Legacy source" |

## Spreadsheet ingestion (explored)

Verified against the running API. These are facts about the current
importers, not plans.

**Orders import** (`POST /api/import/commit`, multipart `file=<xlsx>`)
- Planning fails the whole file on any row error. A commit with errors
  returns 200 with `inserted: 0` and the error list. Nothing is written.
- Each row's company must exist, and so must its recipe. Otherwise the error
  is `Company "X" not found in the system` or `Recipe "X" not found or is
  inactive`.
- Recipe matching is case-insensitive. It is not whitespace-insensitive:
  `"4 way  Vegetables"` (double space) and `"Tuna Salad "` (trailing space)
  both fail.
- The `order` table has **no unique constraint** and the import does no
  deduplication. Importing the same file twice doubles the orders.
- The orders workbook has a `Customer` column (company), a `Recipe` column,
  and date columns that accept ISO strings and Excel serials.

**Recipe import** (`POST /api/recipe-imports/commit`)
- An upsert on recipe name. Re-running reports `recipes_updated` rather
  than duplicating. Ingredients are created as needed.
- Input is the 5-column normalised sheet: `Recipe, Ingredient, Amount, Unit,
  Allergens`.

**Company create** (`POST /api/companies`)
- Duplicate names return 409. The seed treats 409 as "already present".

**Name mapping** (`data-doctor map-orders-recipes <orders> <recipes>`)
- Order: exact match, then match after collapsing whitespace and lowercasing,
  then fuzzy.
- Fuzzy requires identical digits (so `12 portions` never maps to `17
  portions`), an edit distance of at most `max(2, len/8)`, and no tie for
  the best candidate.
- Writes `data/<orders> - fixed.xlsx` through `patch-orders-recipes`. Prints
  every decision.
- Current result on the WS orders sheet: 2 whitespace or case fixes, 2 close
  typos (`Cheddar Cheese Slices` to `Cheddar Cheese Slice`, `Scrambled Egg`
  to `Scrambled eggs`), and 9 names with no match.

**Seed** (`scripts/seed-data.sh`, run by `up.sh` after the API is healthy;
`--no-data` skips it)
1. Companies from the orders workbook.
2. Recipes from the recipes workbook.
3. Map orders' recipe names with data-doctor.
4. Preview the fixed workbook and report what still blocks it.

Source files, all in `data/` (gitignored):
- `WS 26 Master Prod Sheet Week 3 - June 8(1).xlsx`: orders (350 data rows,
  12 customers).
- `Recipes MoM - patched - normalized.xlsx`: recipes (1,697 rows, 248 recipes).

## Decided

- Orders are imported only when every company and recipe resolves. No partial
  imports, and no silent drops.
- Name mapping may fix whitespace, case and close typos. It may not change
  numbers or product identity. Every mapping is printed.
- The seed never writes orders on its own yet. See "Open" for the guard.
- Dev data can be rebuilt at will. Production is migrated only from a
  reviewed plan.

## Open

Each needs a decision from the owner before code.

1. **Nine orders recipe names have no recipe.** Options: add the recipes
   (with ingredients) to the recipe sheet, or remove those rows from the
   orders file. Current names:
   - Cinnamon or Cranberry Scone
   - Dinner Roll - mini
   - Iceberg Lettuce - 1 = 12 portions (the sheet has a 17-portion version;
     confirm 12 is intended)
   - Pita Pocket
   - Tofu Pasta Bake no dairy
   - Tofu Pesto Rice
   - Turkey Stew - no Tomato/Potato
   - Vegan Chocolate Chip Cookie
   - Yoggies
2. **Duplicate guard for the seed.** Idea: skip the orders import when orders
   with `order_source = 'excel_import'` already exist, and rebuild with
   `--fresh`. The alternative is a unique key on company, serving date,
   recipe, day and meal, so a repeat import is a no-op. That changes the
   importer.
3. **Shopping list quantities look wrong.** One example shows about 1.6
   million grams of "4 way mix vegetables" in a week. Needs an agreed
   definition of the quantity before any change, and a unit test on the
   calculation.

## Legacy source

Not yet documented. Fill in before migrating from the previous application:

- Location and access method (dump, export, or live read-only connection).
- Schema or export format, and entity counts.
- Entity order and the key that links each entity to the next.
- Mapping decisions, one line each, with the reason.
- Known bad data and how it is handled.
