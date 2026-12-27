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

/// Grams per one unit for mass units. `None` for anything else.
fn grams_per_unit(unit: &str) -> Option<f64> {
    match unit {
        "mg" => Some(0.001),
        "g" => Some(1.0),
        "kg" => Some(1000.0),
        _ => None,
    }
}

/// Units the list knows how to handle. Anything else fails the export.
fn is_known_unit(unit: &str) -> bool {
    grams_per_unit(unit).is_some() || unit == "ml" || unit == "ea"
}

/// Grams of finished food one batch makes: the sum of the mass ingredients.
fn batch_mass_g(ings: &[recipes::RecipeIngredientRow]) -> f64 {
    ings.iter()
        .filter_map(|i| grams_per_unit(&i.unit).map(|f| i.amount * f))
        .sum()
}

/// Scale factor that turns one batch of a recipe into `production` units of it.
///
/// Every ingredient is multiplied by the same factor and keeps its own unit,
/// so grams, ml and counts are never added together:
/// - a recipe with mass ingredients: the batch is its mass in grams and
///   production is `portion_size × order amount` in grams;
/// - a recipe with no mass ingredient but some `ea`: the batch is its count
///   and production is `portion_size × order amount` items. Other ingredients
///   (for example ml) scale by the same ratio. One burger per portion makes
///   30 ml of hoisin per burger.
/// - a recipe with only `ml` ingredients: the batch is its volume and
///   production is `portion_size × order amount`.
///
/// Anything else (no ingredients, or no mass, count or volume) has no batch
/// to scale from, and the export refuses it.
fn scale_ratio(ings: &[recipes::RecipeIngredientRow], production: f64) -> Result<f64, String> {
    let batch_g = batch_mass_g(ings);
    if batch_g > 0.0 {
        return Ok(production / batch_g);
    }
    let ea: f64 = ings
        .iter()
        .filter(|i| i.unit == "ea")
        .map(|i| i.amount)
        .sum();
    let ml: f64 = ings
        .iter()
        .filter(|i| i.unit == "ml")
        .map(|i| i.amount)
        .sum();
    if ea > 0.0 {
        Ok(production / ea)
    } else if ml > 0.0 {
        Ok(production / ml)
    } else {
        Err("no mass, count or volume ingredient to scale from".to_string())
    }
}

/// One order line, as the list needs it.
#[derive(Debug, Clone)]
struct OrderLine {
    pub recipe_id: Option<Uuid>,
    pub portion: Option<f64>,
    pub amount: f64,
}

/// Shopping-list rows for a set of orders. Pure: no database, so the math is
/// testable. Fails (rather than returning a short list) if any order can't be
/// scaled or any ingredient on any ordered recipe would be left out.
fn build_rows(
    lines: &[OrderLine],
    recipe_map: &std::collections::HashMap<Uuid, &recipes::RecipeWithIngredientsRow>,
) -> Result<Vec<Aggregated>, ExportError> {
    let incomplete = |msg: String| ExportError::Incomplete(msg);
    let mut agg: IndexMap<String, Aggregated> = IndexMap::new();
    // Every (name, unit) that must appear, taken from the recipes themselves.
    let mut expected: BTreeSet<String> = BTreeSet::new();

    for line in lines {
        let Some(rid) = line.recipe_id else {
            return Err(incomplete(
                "an order in the window has no recipe".to_string(),
            ));
        };
        let Some(recipe) = recipe_map.get(&rid) else {
            return Err(incomplete(format!(
                "recipe {rid} is missing from the database"
            )));
        };
        let Some(portion) = line.portion else {
            return Err(incomplete(format!(
                "order for \"{}\" has no portion size",
                recipe.name
            )));
        };
        if recipe.ingredients.is_empty() {
            return Err(incomplete(format!(
                "recipe \"{}\" has no ingredients",
                recipe.name
            )));
        }
        if let Some(bad) = recipe.ingredients.iter().find(|i| !is_known_unit(&i.unit)) {
            return Err(incomplete(format!(
                "recipe \"{}\" uses unit \"{}\" for \"{}\", which the list cannot total",
                recipe.name, bad.unit, bad.name
            )));
        }

        let production = portion * line.amount;
        let ratio = scale_ratio(&recipe.ingredients, production).map_err(|why| {
            incomplete(format!(
                "recipe \"{}\" cannot be scaled: {why}",
                recipe.name
            ))
        })?;

        for ing in &recipe.ingredients {
            let key = format!("{}::{}", ing.name, ing.unit);
            expected.insert(key.clone());
            let entry = agg.entry(key).or_insert_with(|| {
                // Allergen names: dedupe + sort for stable output.
                let names: BTreeSet<&str> = ing.allergen.iter().map(|a| a.name.as_str()).collect();
                let allergens = names.into_iter().collect::<Vec<_>>().join(", ");
                Aggregated {
                    name: ing.name.clone(),
                    total_amount: 0.0,
                    unit: ing.unit.clone(),
                    allergens,
                }
            });
            entry.total_amount += ing.amount * ratio;
        }
    }

    // Completeness: every ingredient the window needs has a row with a
    // positive total. This is the guard against a short list.
    let missing: Vec<&String> = expected
        .iter()
        .filter(|k| !matches!(agg.get(*k), Some(a) if a.total_amount > 0.0))
        .collect();
    if !missing.is_empty() {
        return Err(incomplete(format!(
            "shopping list would omit {} ingredient(s): {}",
            missing.len(),
            missing
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }

    Ok(agg.into_values().collect())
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
    let recipe_map: std::collections::HashMap<Uuid, &recipes::RecipeWithIngredientsRow> =
        recipes_vec.iter().map(|r| (r.id, r)).collect();

    let lines: Vec<OrderLine> = orders_vec
        .iter()
        .map(|o| OrderLine {
            recipe_id: o.recipe_id,
            portion: o.portion_size,
            amount: o.amount,
        })
        .collect();

    let mut rows = build_rows(&lines, &recipe_map)?;
    // Sort by ingredient name (case-insensitive), as the TS source did.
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
    use std::collections::HashMap;

    fn ing(name: &str, amount: f64, unit: &str) -> recipes::RecipeIngredientRow {
        recipes::RecipeIngredientRow {
            ingredient_id: Uuid::nil(),
            name: name.to_string(),
            amount,
            unit: unit.to_string(),
            allergen: Vec::new(),
        }
    }

    fn recipe(
        name: &str,
        ings: Vec<recipes::RecipeIngredientRow>,
    ) -> recipes::RecipeWithIngredientsRow {
        recipes::RecipeWithIngredientsRow {
            id: Uuid::new_v4(),
            name: name.to_string(),
            active: true,
            created_at: chrono::Utc::now(),
            price_per_meal: None,
            ingredients: ings,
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

    /// Run `build_rows` for one recipe and a list of (portion, amount) orders.
    fn run(
        rec: &recipes::RecipeWithIngredientsRow,
        orders: &[(Option<f64>, f64)],
    ) -> Result<Vec<Aggregated>, ExportError> {
        let map: HashMap<Uuid, &recipes::RecipeWithIngredientsRow> = HashMap::from([(rec.id, rec)]);
        let lines: Vec<OrderLine> = orders
            .iter()
            .map(|(p, a)| OrderLine {
                recipe_id: Some(rec.id),
                portion: *p,
                amount: *a,
            })
            .collect();
        build_rows(&lines, &map)
    }

    fn total(rows: &[Aggregated], name: &str, unit: &str) -> f64 {
        rows.iter()
            .find(|r| r.name == name && r.unit == unit)
            .unwrap_or_else(|| panic!("no row for {name} ({unit})"))
            .total_amount
    }

    #[test]
    fn batch_mass_counts_only_mass_ingredients() {
        assert_close(batch_mass_g(&four_way()), 100.2);
    }

    #[test]
    fn mix_for_one_order_is_the_share_of_grams_produced() {
        // Week-3 sheet row: Portion Size 100, Order Amount 28 -> 2,800 g of food.
        let rec = recipe("4 way vegetables", four_way());
        let rows = run(&rec, &[(Some(100.0), 28.0)]).unwrap();
        assert_close(
            total(&rows, "4 way mix vegetable", "g"),
            2800.0 * 100.0 / 100.2,
        );
        // Regression: the old formula gave 100 * 2,800 = 280,000 g.
        assert!(total(&rows, "4 way mix vegetable", "g") < 3000.0);
    }

    #[test]
    fn oil_scales_with_the_batch_not_with_grams_of_food() {
        // 1 ml oil per 100.2 g batch. 2,800 g of food is 2,800 / 100.2 batches,
        // so about 27.9 ml of oil. Scaling ml by grams would give 2,800 ml.
        let rec = recipe("4 way vegetables", four_way());
        let rows = run(&rec, &[(Some(100.0), 28.0)]).unwrap();
        assert_close(total(&rows, "Oil - Sunflower", "ml"), 2800.0 / 100.2);
    }

    #[test]
    fn smaller_portion_scales_the_same_recipe_down() {
        // MIYM row: Portion Size 75, Order Amount 8 -> 600 g of food.
        let rec = recipe("4 way vegetables", four_way());
        let rows = run(&rec, &[(Some(75.0), 8.0)]).unwrap();
        assert_close(
            total(&rows, "4 way mix vegetable", "g"),
            600.0 * 100.0 / 100.2,
        );
    }

    #[test]
    fn kg_ingredient_stays_in_kg() {
        // E2E fixture shape: one 0.1 kg ingredient, portion 100 g, 90 orders.
        let rec = recipe("Butter Chicken", vec![ing("Diced Chicken", 0.1, "kg")]);
        let rows = run(&rec, &[(Some(100.0), 90.0)]).unwrap();
        assert_close(total(&rows, "Diced Chicken", "kg"), 9.0);
    }

    #[test]
    fn mg_is_converted_through_grams() {
        let rec = recipe(
            "Seasoned",
            vec![ing("Salt", 500.0, "mg"), ing("Mix", 100.0, "g")],
        );
        let rows = run(&rec, &[(Some(1005.0), 1.0)]).unwrap();
        // 500 mg salt in a 100.5 g batch, scaled to 1,005 g of food = 5 g = 5,000 mg.
        assert_close(total(&rows, "Salt", "mg"), 5000.0);
    }

    #[test]
    fn count_only_recipe_is_one_per_portion() {
        // Sheet rows: Apple, 1 ea per portion, 175 ordered.
        let rec = recipe("Apple", vec![ing("Apple", 1.0, "ea")]);
        let rows = run(&rec, &[(Some(1.0), 175.0)]).unwrap();
        assert_close(total(&rows, "Apple", "ea"), 175.0);
    }

    #[test]
    fn count_recipe_with_several_per_portion() {
        // Biscoff Biscuits: 3 ea per portion, portion 3, 24 ordered -> 72 biscuits.
        let rec = recipe("Biscoff Biscuits", vec![ing("Biscoff Biscuits", 3.0, "ea")]);
        let rows = run(&rec, &[(Some(3.0), 24.0)]).unwrap();
        assert_close(total(&rows, "Biscoff Biscuits", "ea"), 72.0);
    }

    #[test]
    fn ml_only_recipe_scales_by_its_volume() {
        let rec = recipe(
            "Dressing",
            vec![
                ing("Oil - Olive", 10.0, "ml"),
                ing("Lemon Juice", 5.0, "ml"),
            ],
        );
        let rows = run(&rec, &[(Some(2.0), 3.0)]).unwrap();
        // production 6 against a 15 ml batch: 10 ml -> 4 ml, 5 ml -> 2 ml.
        assert_close(total(&rows, "Oil - Olive", "ml"), 4.0);
        assert_close(total(&rows, "Lemon Juice", "ml"), 2.0);
    }

    #[test]
    fn order_without_portion_size_fails_instead_of_dropping() {
        let rec = recipe("4 way vegetables", four_way());
        let err = run(&rec, &[(None, 28.0)]).unwrap_err();
        assert!(err.to_string().contains("no portion size"), "{err}");
    }

    #[test]
    fn recipe_with_no_ingredients_fails() {
        let rec = recipe("Empty", vec![]);
        let err = run(&rec, &[(Some(1.0), 1.0)]).unwrap_err();
        assert!(err.to_string().contains("no ingredients"), "{err}");
    }

    #[test]
    fn unknown_unit_fails_instead_of_dropping() {
        let rec = recipe("Odd", vec![ing("Mystery", 2.0, "cup")]);
        let err = run(&rec, &[(Some(1.0), 1.0)]).unwrap_err();
        assert!(err.to_string().contains("cup"), "{err}");
    }

    #[test]
    fn hoisin_burger_scales_by_the_burger_count() {
        // Hoisin Beef Burger: 1 burger and 30 ml hoisin per portion. No mass.
        let rec = recipe(
            "Hoisin Beef Burger",
            vec![
                ing("Beef Burger - Halal", 1.0, "ea"),
                ing("Hoisin Sauce", 30.0, "ml"),
            ],
        );
        let rows = run(&rec, &[(Some(1.0), 10.0)]).unwrap();
        assert_close(total(&rows, "Beef Burger - Halal", "ea"), 10.0);
        assert_close(total(&rows, "Hoisin Sauce", "ml"), 300.0);
    }

    #[test]
    fn ml_only_recipe_without_count_still_scales() {
        let rec = recipe("Water", vec![ing("Water", 500.0, "ml")]);
        let rows = run(&rec, &[(Some(250.0), 2.0)]).unwrap();
        assert_close(total(&rows, "Water", "ml"), 500.0);
    }

    #[test]
    fn every_ingredient_of_every_ordered_recipe_appears() {
        let a = recipe("4 way vegetables", four_way());
        let b = recipe("Apple", vec![ing("Apple", 1.0, "ea")]);
        let c = recipe("Dressing", vec![ing("Oil - Olive", 10.0, "ml")]);
        let map: HashMap<Uuid, &recipes::RecipeWithIngredientsRow> =
            [&a, &b, &c].into_iter().map(|r| (r.id, r)).collect();
        let lines = vec![
            OrderLine {
                recipe_id: Some(a.id),
                portion: Some(100.0),
                amount: 28.0,
            },
            OrderLine {
                recipe_id: Some(b.id),
                portion: Some(1.0),
                amount: 175.0,
            },
            OrderLine {
                recipe_id: Some(c.id),
                portion: Some(2.0),
                amount: 3.0,
            },
        ];
        let rows = build_rows(&lines, &map).unwrap();
        let keys: BTreeSet<String> = rows
            .iter()
            .map(|r| format!("{}::{}", r.name, r.unit))
            .collect();
        let want: BTreeSet<String> = [
            "4 way mix vegetable::g",
            "Oil - Sunflower::ml",
            "Salt - Coarse - Kosher::g",
            "Spice - Pepper - Black - Ground::g",
            "Apple::ea",
            "Oil - Olive::ml",
        ]
        .map(String::from)
        .into_iter()
        .collect();
        assert_eq!(keys, want);
        assert!(rows.iter().all(|r| r.total_amount > 0.0));
    }
}
