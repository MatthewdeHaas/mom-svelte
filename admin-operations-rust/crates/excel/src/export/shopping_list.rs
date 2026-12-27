//! Shopping-list sheet. Port of
//! `src/lib/excel/export/shopping-list.ts` (removed; see git history at 3bfb387e / f8bf2716).
//!
//! Pulls every order in the window, fetches recipe-with-ingredients
//! for the referenced recipe set, then aggregates ingredients by
//! `(name, unit)` — same name with a different unit stays on its own
//! row so the kitchen's shopping list isn't lying about g vs kg.
//!
//! Aggregation math is identical to TS:
//!     production_qty = portion_size * amount  (or just amount if NULL)
//!     contribution   = recipe_ingredient.amount * production_qty
//! Final `total_amount` is rounded to 3 decimals before emit so float
//! noise doesn't make two identical semantic inputs render as
//! `3.0000000004` and `3.0`.
//!
//! Byte-identical determinism matches `production_order`: workbook
//! metadata is zeroed + creation_time pinned to the DOS epoch, then
//! the final bytes run through [`crate::determinism::pin_xlsx_bytes`]
//! to rewrite every ZIP entry's mtime and scrub the "Unknown"
//! fallbacks in `docProps/core.xml`.

use std::collections::BTreeSet;

use chrono::NaiveDate;
use db::queries::orders::{self, OrderFilters};
use db::queries::recipes;
use indexmap::IndexMap;
use rust_xlsxwriter::{Color, DocProperties, ExcelDateTime, Format, FormatAlign, Workbook};
use sqlx::PgPool;
use uuid::Uuid;

use super::ExportError;
use crate::determinism::pin_xlsx_bytes;

/// Aggregated row for a `(ingredient_name, unit)` pair. Local to this
/// module — the sheet writer is the only consumer.
#[derive(Debug)]
struct Aggregated {
    name: String,
    total_amount: f64,
    unit: String,
    allergens: String,
}

/// Grams per one unit for mass units. `None` for anything that isn't mass
/// (ml, ea, ...): those can't be converted to grams from the recipe data.
fn grams_per_unit(unit: &str) -> Option<f64> {
    match unit {
        "mg" => Some(0.001),
        "g" => Some(1.0),
        "kg" => Some(1000.0),
        _ => None,
    }
}

/// Grams of finished food one batch of a recipe makes, derived from its
/// ingredient list: the sum of the mass ingredients, converted to grams.
/// Non-mass ingredients are not counted; see `ingredient_qty`.
fn batch_mass_g(ings: &[recipes::RecipeIngredientRow]) -> f64 {
    ings.iter()
        .filter_map(|i| grams_per_unit(&i.unit).map(|f| i.amount * f))
        .sum()
}

/// Quantity of `ing` needed to produce `production_g` grams of its recipe,
/// returned in the ingredient's own unit (so 0.1 kg stays kg).
/// The unit factor cancels: `amount × f / batch_g × production_g / f`.
/// Returns `None` for non-mass ingredients, which are left off the list.
fn ingredient_qty(
    ing: &recipes::RecipeIngredientRow,
    batch_g: f64,
    production_g: f64,
) -> Option<f64> {
    grams_per_unit(&ing.unit)?;
    if batch_g <= 0.0 {
        return None;
    }
    Some(ing.amount / batch_g * production_g)
}

/// Build the shopping-list xlsx. `from` / `to` are inclusive on
/// `serving_date` — same window semantics as the TS source.
pub async fn generate(
    pool: &PgPool,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<u8>, ExportError> {
    let filters = OrderFilters {
        serving_date_from: Some(from),
        serving_date_to: Some(to),
        ..Default::default()
    };
    let orders_vec = orders::list(pool, &filters).await?;

    // Unique recipe ids. BTreeSet keeps the input to the fetch sorted
    // so test fixtures don't flap on HashMap iteration order.
    let recipe_ids: Vec<Uuid> = {
        let mut set = BTreeSet::new();
        for o in &orders_vec {
            if let Some(rid) = o.recipe_id {
                set.insert(rid);
            }
        }
        set.into_iter().collect()
    };

    let recipes_vec = recipes::get_with_ingredients_by_ids(pool, &recipe_ids).await?;

    // id → recipe lookup; TS `getRecipesWithIngredientsByIds` returns a
    // Map, this helper returns a Vec, so index it ourselves.
    let recipe_map: std::collections::HashMap<Uuid, &recipes::RecipeWithIngredientsRow> =
        recipes_vec.iter().map(|r| (r.id, r)).collect();

    // Aggregate by `name::unit`. IndexMap preserves insertion order so
    // tests that round-trip the output can read it back in a stable
    // sequence.
    let mut agg: IndexMap<String, Aggregated> = IndexMap::new();

    for order in &orders_vec {
        let Some(rid) = order.recipe_id else { continue };
        let Some(recipe) = recipe_map.get(&rid) else {
            continue;
        };
        // Orders without a portion size can't be turned into grams; skip them.
        let Some(portion) = order.portion_size else {
            continue;
        };
        let production_g = portion * order.amount;
        let batch_g = batch_mass_g(&recipe.ingredients);

        for ing in &recipe.ingredients {
            let Some(qty) = ingredient_qty(ing, batch_g, production_g) else {
                continue;
            };
            let key = format!("{}::{}", ing.name, ing.unit);
            let entry = agg.entry(key).or_insert_with(|| {
                // Allergen names: dedupe + sort for stable output.
                // BTreeSet handles both in one shot.
                let names: BTreeSet<&str> = ing.allergen.iter().map(|a| a.name.as_str()).collect();
                let allergens = names.into_iter().collect::<Vec<_>>().join(", ");
                Aggregated {
                    name: ing.name.clone(),
                    total_amount: 0.0,
                    unit: ing.unit.clone(),
                    allergens,
                }
            });
            entry.total_amount += qty;
        }
    }

    // Sort by ingredient name (case-insensitive). TS uses
    // `localeCompare(..., { sensitivity: 'base' })` — the ASCII-fold
    // here matches for the ingredient names we actually ship (no
    // non-ASCII in the dataset today). If that changes, swap to
    // `unicase` / `caseless`.
    let mut rows: Vec<Aggregated> = agg.into_values().collect();
    rows.sort_by_key(|a| a.name.to_lowercase());

    build_workbook(&rows)
}

/// Column widths and headers — kept as a module-level const for the
/// same reason production_order does: easy diff against TS source.
const HEADERS: &[(&str, f64)] = &[
    ("Ingredient", 32.0),
    ("Total Amount", 14.0),
    ("Unit", 10.0),
    ("Allergens", 36.0),
];

fn build_workbook(rows: &[Aggregated]) -> Result<Vec<u8>, ExportError> {
    let mut wb = Workbook::new();

    // Pin all workbook metadata so docProps/core.xml is deterministic.
    // Mirrors `production_order::build_workbook`; see that module for
    // the full rationale.
    let epoch = ExcelDateTime::from_ymd(1980, 1, 1)?;
    let props = DocProperties::new()
        .set_author("")
        .set_title("")
        .set_subject("")
        .set_company("")
        .set_manager("")
        .set_comment("")
        .set_keywords("")
        .set_category("")
        .set_status("")
        .set_hyperlink_base("")
        .set_creation_datetime(&epoch);
    wb.set_properties(&props);

    let ws = wb.add_worksheet();
    ws.set_name("Shopping List")?;

    // Header styling: brand green (distinct from production sheet
    // blue), bold white, centered.
    let header_fmt = Format::new()
        .set_bold()
        .set_font_color(Color::RGB(0xFFFFFF))
        .set_background_color(Color::RGB(0x375623))
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter);

    for (idx, (title, width)) in HEADERS.iter().enumerate() {
        let col = idx as u16;
        ws.write_with_format(0, col, *title, &header_fmt)?;
        ws.set_column_width(col, *width)?;
    }
    ws.set_row_height(0, 20.0)?;

    // Column number format for Total Amount — matches TS `#,##0.###`.
    let amount_fmt = Format::new().set_num_format("#,##0.###");
    ws.set_column_format(1, &amount_fmt)?;

    // Pre-built per-cell formats. Banded variants fold the stripe
    // fill into a single Format so `write_with_format` is one call
    // per cell.
    let center = Format::new().set_align(FormatAlign::Center);
    let right_amount = Format::new()
        .set_align(FormatAlign::Right)
        .set_num_format("#,##0.###");
    let stripe = Color::RGB(0x00F2_F8F0);
    let plain_band = Format::new().set_background_color(stripe);
    let right_band = Format::new()
        .set_align(FormatAlign::Right)
        .set_num_format("#,##0.###")
        .set_background_color(stripe);
    let center_band = Format::new()
        .set_align(FormatAlign::Center)
        .set_background_color(stripe);

    for (i, r) in rows.iter().enumerate() {
        let row = (i as u32) + 1;
        // Spreadsheet row = i + 2; even when (i+2) % 2 == 0 → i even.
        let banded = i % 2 == 0;

        // Match TS: `Math.round(x * 1000) / 1000` on the amount so the
        // display is a clean 3-decimal value regardless of float noise.
        let amount = (r.total_amount * 1000.0).round() / 1000.0;

        // Ingredient — plain text, stripe only when banded.
        if banded {
            ws.write_string_with_format(row, 0, &r.name, &plain_band)?;
        } else {
            ws.write_string(row, 0, &r.name)?;
        }

        // Total Amount — right aligned + 3-decimal number format.
        let amount_cell = if banded { &right_band } else { &right_amount };
        ws.write_number_with_format(row, 1, amount, amount_cell)?;

        // Unit — centered.
        let unit_cell = if banded { &center_band } else { &center };
        ws.write_string_with_format(row, 2, &r.unit, unit_cell)?;

        // Allergens — plain text, stripe only when banded.
        if banded {
            ws.write_string_with_format(row, 3, &r.allergens, &plain_band)?;
        } else {
            ws.write_string(row, 3, &r.allergens)?;
        }
    }

    ws.set_freeze_panes(1, 0)?;

    let bytes = wb.save_to_buffer()?;
    pin_xlsx_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ing(name: &str, amount: f64, unit: &str) -> recipes::RecipeIngredientRow {
        recipes::RecipeIngredientRow {
            ingredient_id: Uuid::nil(),
            name: name.to_string(),
            amount,
            unit: unit.to_string(),
            allergen: Vec::new(),
        }
    }

    /// Recipe "4 way vegetables" as it appears in the recipe sheet.
    fn four_way() -> Vec<recipes::RecipeIngredientRow> {
        vec![
            ing("4 way mix vegetable", 100.0, "g"),
            ing("Oil - Sunflower", 1.0, "ml"),
            ing("Salt - Coarse - Kosher", 0.1, "g"),
            ing("Spice - Pepper - Black - Ground", 0.1, "g"),
        ]
    }

    fn assert_close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn batch_mass_counts_only_gram_ingredients() {
        assert_close(batch_mass_g(&four_way()), 100.2);
    }

    #[test]
    fn mix_for_one_order_is_the_share_of_grams_produced() {
        // Order row from the week-3 sheet: Portion Size 100, Order Amount 28.
        let batch = batch_mass_g(&four_way());
        let production_g = 100.0 * 28.0; // 2,800 g of food
        let mix = ingredient_qty(&four_way()[0], batch, production_g).unwrap();
        // 100 g of mix per 100.2 g batch, scaled to 2,800 g of food.
        assert_close(mix, 2800.0 * 100.0 / 100.2);
        // Regression: the old formula gave 100 * 2,800 = 280,000 g.
        assert!(mix < 3000.0);
    }

    #[test]
    fn smaller_portion_scales_the_same_recipe_down() {
        // MIYM row: Portion Size 75, Order Amount 8 -> 600 g of food.
        let batch = batch_mass_g(&four_way());
        let mix = ingredient_qty(&four_way()[0], batch, 75.0 * 8.0).unwrap();
        assert_close(mix, 600.0 * 100.0 / 100.2);
    }

    #[test]
    fn non_gram_ingredients_are_not_converted() {
        let batch = batch_mass_g(&four_way());
        assert!(ingredient_qty(&four_way()[1], batch, 2800.0).is_none());
    }

    #[test]
    fn kg_ingredient_stays_in_kg() {
        // E2E fixture shape: one 0.1 kg ingredient, portion 100 g, 90 orders.
        let recipe = vec![ing("Diced Chicken", 0.1, "kg")];
        let batch = batch_mass_g(&recipe);
        assert_close(batch, 100.0);
        assert_close(
            ingredient_qty(&recipe[0], batch, 100.0 * 90.0).unwrap(),
            9.0,
        );
    }

    #[test]
    fn mg_is_converted_through_grams() {
        let recipe = vec![ing("Salt", 500.0, "mg"), ing("Mix", 100.0, "g")];
        let batch = batch_mass_g(&recipe);
        assert_close(batch, 100.5);
        // 500 mg of salt in a 100.5 g batch, scaled to 1,005 g of food = 5 g = 5,000 mg.
        assert_close(ingredient_qty(&recipe[0], batch, 1005.0).unwrap(), 5000.0);
    }

    #[test]
    fn empty_batch_yields_nothing() {
        assert!(ingredient_qty(&ing("x", 1.0, "g"), 0.0, 100.0).is_none());
    }
}
