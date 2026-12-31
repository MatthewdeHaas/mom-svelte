//! Full import pipeline. Mirrors `importOrdersFromRows` in
//! `src/lib/server/queries/imports.ts:472-644`.
//!
//! `plan_import` runs the 7-step pipeline (parse → analyse → stop →
//! mismatch → normalise → validate → resolve) and returns an
//! `ImportPlan`. It does NOT write to the DB — the API layer decides
//! whether to insert (commit) or discard (preview). This split keeps
//! both endpoints exercising the same code path and makes the
//! integration test trivial: parse once, assert once.
//!
//! Error strategy mirrors TS: collect ALL row-level errors across ALL
//! rows before returning. A single bad row aborts the whole import —
//! `plan_import` returns a plan with `errors` populated and `orders`
//! left empty.

use std::collections::HashMap;

use db::queries::{
    companies::{self, CompanyRef},
    orders::InsertOrder,
    recipes::{self, RecipeRef},
};
use domain::{ImportRowError, ImportWarning};
use serde_json::json;
use sqlx::PgPool;

use crate::headers::{analyse, HeaderAnalysis, F_AMOUNT, F_COMPANY, F_RECIPE};
use crate::normalise::{normalise_row, NormalisedRow};
use crate::parse::{parse_workbook, Cell, ParsedWorkbook};
use crate::validate::{validate_row, ParsedRow};

// ---------------------------------------------------------------------------
// Resolver — the only piece of `plan_import` that needs DB access. The pure
// pipeline below takes a `&dyn Resolver`, which lets property tests target
// `plan_import_pure` without an async runtime or a pool. The production
// path (`plan_import`) batch-fetches names into a `MapResolver` and reuses
// the same pure body.
// ---------------------------------------------------------------------------

/// Case-insensitive company + active-recipe lookup. Implementors must
/// match the SQL contract of `companies::get_by_name` /
/// `recipes::get_by_name_active`: lookup is case-insensitive, inactive
/// recipes are hidden, inactive companies are returned (the pure
/// pipeline needs to distinguish "not found" from "inactive" to pick
/// the right error message).
pub trait Resolver {
    fn company(&self, name: &str) -> Option<CompanyRef>;
    fn recipe(&self, name: &str) -> Option<RecipeRef>;
}

/// HashMap-backed resolver. Keys MUST be lowercased — matches what
/// `companies::get_many_by_name` / `recipes::get_many_by_name_active`
/// return, and what the lookup methods below use.
pub struct MapResolver {
    pub companies: HashMap<String, CompanyRef>,
    pub recipes: HashMap<String, RecipeRef>,
}

impl Resolver for MapResolver {
    fn company(&self, name: &str) -> Option<CompanyRef> {
        self.companies.get(&name.to_lowercase()).cloned()
    }
    fn recipe(&self, name: &str) -> Option<RecipeRef> {
        self.recipes.get(&name.to_lowercase()).cloned()
    }
}

/// What `plan_import` produces. `orders` is only populated when
/// `errors.is_empty()` — otherwise the caller returns the plan as-is
/// (no inserts).
#[derive(Debug)]
pub struct ImportPlan {
    pub orders: Vec<InsertOrder>,
    pub warnings: Vec<ImportWarning>,
    pub errors: Vec<ImportRowError>,
    pub row_count: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("workbook parse failed: {0}")]
    Parse(#[from] crate::parse::ParseError),
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
}

/// Async entry point used by the API. Prefetches every distinct
/// company / recipe name the workbook mentions into a `MapResolver`
/// so the pure body below never touches the pool. Property tests
/// bypass this wrapper and target `plan_import_pure` directly.
pub async fn plan_import(
    bytes: &[u8],
    created_by: &str,
    pool: &PgPool,
) -> Result<ImportPlan, ImportError> {
    // Peek at the workbook to collect the names we need to resolve.
    // We re-parse inside `plan_import_pure` — the parse step is cheap
    // relative to the DB round-trip we save by batching, and keeping
    // the pure entry point self-contained is worth more than
    // threading a parsed workbook through.
    //
    // `collect_distinct_names` MUST consult the same header alias
    // layer (`COLUMN_MAP`) the normaliser uses — otherwise sheets
    // whose company column is "company" / "Customer" / etc. silently
    // produce an empty prefetch list, every lookup misses, and every
    // row surfaces as "Company X not found in the system". The
    // single-name path (`get_by_name` in `plan_import_pure` via the
    // resolver) uses the normalised value regardless, so the mismatch
    // is strictly in the batch path.
    let workbook = parse_workbook(bytes)?;
    let analysis = analyse(&workbook.headers);
    let (co_names, re_names) = collect_distinct_names(&workbook, &analysis);

    let companies_map = companies::get_many_by_name(pool, &co_names).await?;
    let recipes_map = recipes::get_many_by_name_active(pool, &re_names).await?;

    let resolver = MapResolver {
        companies: companies_map,
        recipes: recipes_map,
    };
    plan_import_pure(bytes, created_by, &resolver)
}

/// Collect the distinct values of the company and recipe columns.
///
/// The headers to read are discovered from `analysis.header_to_field`
/// — the SAME alias layer `normalise_row` uses — so every header the
/// normaliser accepts for F_COMPANY / F_RECIPE (`Customer`, `customer`,
/// `company`, `Company`, …) contributes to the prefetch. Hardcoding
/// `["Customer", "customer"]` here silently returned an empty prefetch
/// for any sheet whose header was `company`, causing every row to
/// surface as "Company X not found" — bypassing the resolver entirely.
///
/// Values are passed through verbatim (NOT trimmed) because the
/// validator doesn't trim either — the single-name path was
/// `get_by_name(pool, &p.company)` where `p.company` is whatever the
/// validator produced, trailing whitespace and all. The batched
/// resolver has to agree with that byte-for-byte or lookups miss on
/// sheets with sloppy cells (see `real-client-week-3.xlsx`'s "Tuna
/// Salad " rows). Dedup is case-insensitive via `.to_lowercase()`
/// since the SQL `LOWER(name) = ANY($1)` filter is too.
fn collect_distinct_names(
    workbook: &ParsedWorkbook,
    analysis: &HeaderAnalysis,
) -> (Vec<String>, Vec<String>) {
    // Headers (as they appear in the sheet, verbatim) whose canonical
    // field is company / recipe. Collected once, reused per row.
    let company_headers: Vec<&str> = analysis
        .header_to_field
        .iter()
        .filter_map(|(h, f)| (*f == F_COMPANY).then_some(h.as_str()))
        .collect();
    let recipe_headers: Vec<&str> = analysis
        .header_to_field
        .iter()
        .filter_map(|(h, f)| (*f == F_RECIPE).then_some(h.as_str()))
        .collect();

    // Keyed by lowercased form, holding the first-seen raw value so
    // we send the SQL exactly what the validator will later ask for.
    let mut companies: HashMap<String, String> = HashMap::new();
    let mut recipes: HashMap<String, String> = HashMap::new();
    for row in &workbook.rows {
        for key in &company_headers {
            if let Some(Cell::String(s)) = row.get(*key) {
                if !s.is_empty() {
                    companies
                        .entry(s.to_lowercase())
                        .or_insert_with(|| s.clone());
                }
            }
        }
        for key in &recipe_headers {
            if let Some(Cell::String(s)) = row.get(*key) {
                if !s.is_empty() {
                    recipes.entry(s.to_lowercase()).or_insert_with(|| s.clone());
                }
            }
        }
    }
    (
        companies.into_values().collect(),
        recipes.into_values().collect(),
    )
}

/// Pure synchronous version of the pipeline. Takes a `&dyn Resolver`
/// in place of the pool so property tests can run thousands of cases
/// without an async runtime. Error messages and warning taxonomy are
/// byte-identical to the async wrapper above.
///
/// `created_by` is the user id attached to every inserted order; it's
/// not consulted until the caller actually commits.
pub fn plan_import_pure(
    bytes: &[u8],
    created_by: &str,
    resolver: &dyn Resolver,
) -> Result<ImportPlan, ImportError> {
    let workbook = parse_workbook(bytes)?;
    let mut warnings: Vec<ImportWarning> = Vec::new();
    let mut errors: Vec<ImportRowError> = Vec::new();

    // Sheet-level `extra_sheets_ignored` — matches TS verbatim including
    // the "sheet was" / "sheets were" pluralisation.
    if workbook.extra_sheet_count > 0 {
        let count = workbook.extra_sheet_count;
        warnings.push(ImportWarning::ExtraSheetsIgnored {
            row: None,
            message: format!(
                "{} additional {} ignored; only the first sheet is imported.",
                count,
                if count == 1 {
                    "sheet was"
                } else {
                    "sheets were"
                }
            ),
            details: Some(json!({ "count": count })),
        });
    }

    if workbook.rows.is_empty() {
        return Ok(ImportPlan {
            orders: Vec::new(),
            warnings,
            errors,
            row_count: 0,
        });
    }

    // STEP 1 — header analysis (column map, split-storage, redundant).
    let analysis = analyse(&workbook.headers);
    warnings.extend(analysis.redundant_warnings.iter().cloned());

    // STEP 2 — boilerplate stop.
    let data_rows = truncate_at_boilerplate(&workbook, &analysis, &mut warnings);
    if data_rows.is_empty() {
        return Ok(ImportPlan {
            orders: Vec::new(),
            warnings,
            errors,
            row_count: 0,
        });
    }

    // STEP 3 — item/recipe mismatch (sheet-level, before normalisation
    // strips the Item column).
    emit_item_recipe_mismatches(&analysis, &data_rows, &mut warnings);

    // STEP 4 — per-row normalisation.
    //
    // Rows are stored as `(row_number, NormalisedRow)` tuples rather
    // than a bare vec so the sheet row number is computed once (at
    // normalise time) and preserved across any subsequent filtering.
    // Downstream code reads the stored row_number — never the loop
    // index — so dropping a row during normalisation can't drift
    // later error / warning row numbers off the sheet.
    //
    // Zero-amount filter: the admin workflow pre-populates the sheet
    // with every active customer × recipe × day slot and leaves Amount
    // at literal `0` for the ones NOT ordered this week. Treat these as
    // placeholders — skip the row (don't push to `normalised`) and emit
    // one `ZeroAmountRowSkipped` warning carrying the customer/recipe
    // for the summary line. See D1 of
    // `docs/excel-import.md` for the data behind this
    // (87/87 placeholder rows on the real-client WS 26 sheet, uniformly
    // literal `0`, clustered by customer × recipe). Predicate is WIDE
    // — any row with amount == 0 is skipped regardless of other fields.
    // `validate_row` still has the strict `> 0` check as defense in
    // depth for anything that slips past this filter.
    let mut normalised: Vec<(i64, NormalisedRow)> = Vec::with_capacity(data_rows.len());
    for (i, raw) in data_rows.iter().enumerate() {
        let row_number = (i as i64) + 2;
        let (row, w) = normalise_row(raw, &analysis, row_number);
        warnings.extend(w);

        if is_zero_amount(&row) {
            let (customer, recipe) = customer_recipe_from_raw(raw, &analysis);
            warnings.push(ImportWarning::ZeroAmountRowSkipped {
                row: Some(row_number),
                message: format!(
                    "Row {} skipped: Amount is 0 (placeholder for {} / {}).",
                    row_number,
                    if customer.is_empty() {
                        "(no customer)"
                    } else {
                        customer.as_str()
                    },
                    if recipe.is_empty() {
                        "(no recipe)"
                    } else {
                        recipe.as_str()
                    },
                ),
                details: Some(json!({
                    "customer": customer,
                    "recipe": recipe,
                })),
            });
            continue;
        }

        normalised.push((row_number, row));
    }

    // STEP 5 — per-row validation (no DB calls yet).
    let mut parsed: Vec<(i64, Option<ParsedRow>)> = Vec::with_capacity(normalised.len());
    for (row_number, row) in &normalised {
        match validate_row(row, *row_number) {
            Ok(p) => parsed.push((*row_number, Some(p))),
            Err(errs) => {
                errors.extend(errs);
                parsed.push((*row_number, None));
            }
        }
    }

    if !errors.is_empty() {
        return Ok(ImportPlan {
            orders: Vec::new(),
            warnings,
            errors,
            row_count: data_rows.len(),
        });
    }

    // STEP 6 — resolve company + recipe. TS uses `Promise.all`; we go
    // serial for now — the real-client fixture has 350 rows, ~700
    // lookups, which is a few hundred ms serial. If it ever matters,
    // swap to `futures::future::join_all` with a semaphore.
    let mut insert_orders: Vec<InsertOrder> = Vec::with_capacity(parsed.len());
    for (row_number, p) in parsed.into_iter() {
        let p = p.expect("validated rows are Some when errors is empty");

        let company = resolver.company(&p.company);
        let recipe = resolver.recipe(&p.recipe);

        let mut row_errors: Vec<ImportRowError> = Vec::new();
        match company {
            None => row_errors.push(ImportRowError {
                row: row_number,
                field: Some("company".into()),
                message: format!("Company \"{}\" not found in the system", p.company),
                raw_value: None,
                severity: None,
                suggestion: None,
            }),
            Some(ref c) if !c.active => row_errors.push(ImportRowError {
                row: row_number,
                field: Some("company".into()),
                message: format!(
                    "Company \"{}\" is inactive and cannot receive orders",
                    p.company
                ),
                raw_value: None,
                severity: None,
                suggestion: None,
            }),
            _ => {}
        }
        if recipe.is_none() {
            row_errors.push(ImportRowError {
                row: row_number,
                field: Some("recipe".into()),
                message: format!("Recipe \"{}\" not found or is inactive", p.recipe),
                raw_value: None,
                severity: None,
                suggestion: None,
            });
        }

        if !row_errors.is_empty() {
            errors.extend(row_errors);
            continue;
        }

        let company = company.unwrap();
        let recipe = recipe.unwrap();

        insert_orders.push(InsertOrder {
            company_id: company.id,
            recipe_id: recipe.id,
            created_by: created_by.to_string(),
            order_source: "excel_import",
            // Spreadsheet orders come from the client's own workbook, so they
            // are confirmed on arrival. Only external (portal) orders still
            // need an explicit confirmation step.
            status: "confirmed",
            meal_category: p.meal_category,
            amount: p.amount,
            portion_size: p.portion_size,
            day: p.day,
            serving_date: p.serving_date,
            shipment_date: p.shipment_date,
            frozen: matches!(p.storage, Some('f')),
            chilled: matches!(p.storage, Some('c')),
            recurring: false,
            client: p.client,
        });
    }

    if !errors.is_empty() {
        return Ok(ImportPlan {
            orders: Vec::new(),
            warnings,
            errors,
            row_count: data_rows.len(),
        });
    }

    let row_count = insert_orders.len();
    Ok(ImportPlan {
        orders: insert_orders,
        warnings,
        errors,
        row_count,
    })
}

/// True if the normalised row's amount field is literal numeric `0`.
///
/// Blank / missing / non-numeric cells fall through to `validate_row`'s
/// "Amount is required" branch and surface as errors — this filter is
/// deliberately narrow to `Number(0)`. See STEP 4 for the data behind
/// the WIDE predicate (87/87 placeholder rows on the real-client sheet
/// were uniformly literal `0`).
fn is_zero_amount(row: &crate::normalise::NormalisedRow) -> bool {
    match row.get(F_AMOUNT) {
        Some(serde_json::Value::Number(n)) => n.as_f64() == Some(0.0),
        _ => false,
    }
}

/// Pull customer + recipe strings off the RAW row for the warning's
/// details payload. The normalised row's company/recipe cells have
/// already been coerced to `Value::String` but we want the operator-
/// visible source text (no trim, no case change) for the summary line.
/// Reverse-looks the headers off `analysis.header_to_field` — same
/// alias layer every other importer stage uses.
fn customer_recipe_from_raw(
    raw: &HashMap<String, Cell>,
    analysis: &HeaderAnalysis,
) -> (String, String) {
    let header_for = |field: &str| -> Option<&str> {
        analysis
            .header_to_field
            .iter()
            .find_map(|(h, f)| (*f == field).then_some(h.as_str()))
    };
    let read = |field: &str| -> String {
        header_for(field)
            .and_then(|h| raw.get(h))
            .map(|c| match c {
                Cell::String(s) => s.clone(),
                Cell::Date(s) => s.clone(),
                Cell::Bool(b) => b.to_string(),
                Cell::Number(n) => n.to_string(),
                Cell::Null => String::new(),
            })
            .unwrap_or_default()
    };
    (read(F_COMPANY), read(F_RECIPE))
}

/// Scan rows for the first boilerplate marker; return the slice before
/// it and emit `boilerplate_row_stopped` on hit. Mirrors the TS
/// `for` loop that uses `rawRows.slice(0, i)`.
fn truncate_at_boilerplate<'a>(
    workbook: &'a ParsedWorkbook,
    analysis: &HeaderAnalysis,
    warnings: &mut Vec<ImportWarning>,
) -> Vec<&'a HashMap<String, Cell>> {
    let total = workbook.rows.len();
    for (i, row) in workbook.rows.iter().enumerate() {
        if is_boilerplate(row, analysis.item_header.as_deref()) {
            let row_number = (i as i64) + 2;
            let dropped = total - i;
            warnings.push(ImportWarning::BoilerplateRowStopped {
                row: Some(row_number),
                message: format!(
                    "Stopped reading at boilerplate row {}; {} trailing {} ignored.",
                    row_number,
                    dropped,
                    if dropped == 1 { "row" } else { "rows" }
                ),
                details: Some(json!({
                    "stopped_at": row_number,
                    "dropped_count": dropped,
                })),
            });
            return workbook.rows[..i].iter().collect();
        }
    }
    workbook.rows.iter().collect()
}

/// Check Customer / Recipe / Item cells against boilerplate tokens.
/// Mirrors `isBoilerplateRow` in `imports.ts:441-460` — the TS version
/// explicitly reads `Customer`/`customer`/`Recipe`/`recipe` keys.
fn is_boilerplate(raw: &HashMap<String, Cell>, item_header: Option<&str>) -> bool {
    let mut candidates: Vec<&str> = Vec::new();
    for key in ["Customer", "customer", "Recipe", "recipe"] {
        if let Some(Cell::String(s)) = raw.get(key) {
            candidates.push(s.as_str());
        }
    }
    if let Some(h) = item_header {
        if let Some(Cell::String(s)) = raw.get(h) {
            candidates.push(s.as_str());
        }
    }

    for text in candidates {
        if crate::boilerplate::is_boilerplate(Some(text), None, None) {
            return true;
        }
    }
    false
}

/// Scan data rows for item vs recipe mismatches when an Item column
/// is present. Mirrors step 3 of `importOrdersFromRows`.
fn emit_item_recipe_mismatches(
    analysis: &HeaderAnalysis,
    rows: &[&HashMap<String, Cell>],
    warnings: &mut Vec<ImportWarning>,
) {
    let Some(item_header) = analysis.item_header.as_deref() else {
        return;
    };

    // Find the ORIGINAL header that maps to the `recipe` field. The TS
    // path reads `row['Recipe'] ?? row['recipe']`; we honour the full
    // header_to_field map so renamed-but-canonical columns still work.
    let recipe_header: Option<&str> = analysis
        .header_to_field
        .iter()
        .find(|(_, field)| **field == F_RECIPE)
        .map(|(h, _)| h.as_str());

    for (i, row) in rows.iter().enumerate() {
        let item_val = row.get(item_header).and_then(|c| match c {
            Cell::String(s) => Some(s.as_str()),
            _ => None,
        });
        let recipe_val = recipe_header
            .and_then(|h| row.get(h))
            .and_then(|c| match c {
                Cell::String(s) => Some(s.as_str()),
                _ => None,
            });

        let (Some(item), Some(recipe)) = (item_val, recipe_val) else {
            continue;
        };
        let item_t = item.trim();
        let recipe_t = recipe.trim();
        if item_t.is_empty() || recipe_t.is_empty() {
            continue;
        }
        if item_t.eq_ignore_ascii_case(recipe_t) {
            continue;
        }

        warnings.push(ImportWarning::ItemRecipeMismatch {
            row: Some((i as i64) + 2),
            message: format!(
                "Item \"{}\" differs from Recipe \"{}\"; Recipe wins.",
                item_t, recipe_t
            ),
            details: Some(json!({
                "item": item_t,
                "recipe": recipe_t,
            })),
        });
    }
}
