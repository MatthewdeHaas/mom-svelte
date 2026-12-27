//! `data-doctor` — small inspections and transforms for the `data/` workbooks.
//! `map-orders-recipes` is what the seed uses; the others are one-off helpers.
//!
//! Subcommands:
//!   inspect-recipes <path> <row>[,<row>...]
//!       Dump the given 1-based row numbers from a 3-col Recipes MoM
//!       sheet (`Recipe, Amount, Ingredient`). The row index is the one
//!       `xlsx-peek --kind recipes` reports in its `errors` array —
//!       header row is 1, first data row is 2, etc. Also prints the 2
//!       rows above and below each hit so the recipe/context is visible
//!       (a mid-recipe blank-amount row needs its sibling rows to make
//!       sense).
//!
//!   companies <path>
//!       Enumerate distinct values from the "Customer" column of a WS
//!       orders workbook. Sorted case-insensitively; duplicates and
//!       whitespace variants shown with a (count) suffix.
//!
//!   patch-recipes <path> <row>=<amount>[,<row>=<amount>...]
//!       Rewrite the Amount cells at the given 1-based row numbers in a
//!       3-col Recipes MoM sheet. Writes `<stem> - patched.xlsx`
//!       beside the input. Every other cell passes through unchanged.
//!       Values are written as strings so unit-baked-in cells like
//!       `"1 ea"` / `"33.33 ml"` keep the exact text the
//!       recipes-normalise splitter expects.
//!
//!   list-recipes <path>
//!       Dump every distinct Recipe value from a 5-col normalized
//!       recipes sheet (`Recipe, Ingredient, Amount, Unit, Allergens`).
//!       Sorted case-insensitively; one per line. Useful for diffing
//!       against the Recipe column of an orders sheet to find
//!       capitalization drift or genuinely missing recipes.
//!
//!   diff-order-recipes <orders-path> <recipes-path>
//!       Cross-check every distinct Recipe value in an orders sheet
//!       against the Recipe column of a normalized recipes sheet.
//!       Reports each missing name with its closest match (if any) by
//!       lowercased-trimmed exact + near-prefix comparison. Useful to
//!       tell "capitalization/whitespace drift" from "genuinely
//!       missing recipe" before uploading orders.
//!
//!   patch-orders <path> <row>=<new-recipe>[,...]
//!       Rewrite the Recipe cells at the given 1-based row numbers in
//!       an orders workbook. Writes `<stem> - fixed.xlsx` beside the
//!       input. Preserves the date-format fix on Serving/Shipment Date
//!       columns. Every other cell passes through unchanged. Use `_DROP_`
//!       as the new-recipe value to delete the row entirely (for rows
//!       whose Recipe doesn't exist in the DB and has no equivalent).
//!
//!   shift-orders <path> <target-monday-YYYY-MM-DD>
//!       Rewrite an orders workbook with Serving Date + Shipment Date
//!       shifted so the earliest Serving Date lands on <target-monday>.
//!       Writes `<stem> - shifted.xlsx` beside the input. Every other
//!       column is passed through unchanged (same cell type, same
//!       value). The dates come out as ISO strings — calamine's
//!       date-parsing in the importer accepts both ISO strings and
//!       Excel date serials.
//!
//! Usage:
//!     cargo run --release -p excel --example data-doctor -- \
//!         inspect-recipes "data/Recipes MoM.xlsx" 127,312,685,886,897,927,1469
//!     cargo run --release -p excel --example data-doctor -- \
//!         companies "data/WS 26 Master Prod Sheet Week 3 - June 8(1).xlsx"
//!     cargo run --release -p excel --example data-doctor -- \
//!         shift-orders "data/WS 26 Master Prod Sheet Week 3 - June 8(1).xlsx" 2026-10-20

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use calamine::{open_workbook_auto, Data, Reader};
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use rust_xlsxwriter::{ExcelDateTime, Format, Workbook};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        eprintln!("usage: data-doctor <inspect-recipes|companies|shift-orders> ...");
        return ExitCode::from(2);
    };

    let rest: Vec<&str> = args[1..].iter().map(String::as_str).collect();
    let result = match cmd.as_str() {
        "inspect-recipes" => run_inspect_recipes(&rest),
        "patch-recipes" => run_patch_recipes(&rest),
        "companies" => run_companies(&rest),
        "shift-orders" => run_shift_orders(&rest),
        "patch-orders-recipes" => run_patch_orders_recipes(&rest),
        "map-orders-recipes" => run_map_orders_recipes(&rest),
        other => {
            eprintln!("unknown subcommand: {other:?}");
            Err("expected one of: inspect-recipes, patch-recipes, companies, shift-orders, patch-orders-recipes, map-orders-recipes".to_string())
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(1)
        }
    }
}

// ---------------------------------------------------------------------------
// inspect-recipes
// ---------------------------------------------------------------------------

fn run_inspect_recipes(args: &[&str]) -> Result<(), String> {
    let [path, rows_arg] = args else {
        return Err("usage: inspect-recipes <path> <row>[,<row>...]".to_string());
    };
    let path = Path::new(path);
    let targets: Vec<usize> = rows_arg
        .split(',')
        .map(|s| {
            s.trim()
                .parse::<usize>()
                .map_err(|e| format!("bad row {s:?}: {e}"))
        })
        .collect::<Result<_, _>>()?;

    let mut wb = open_workbook_auto(path).map_err(|e| format!("open xlsx: {e}"))?;
    let sheet = wb
        .sheet_names()
        .first()
        .cloned()
        .ok_or_else(|| "no sheets".to_string())?;
    let range = wb
        .worksheet_range(&sheet)
        .map_err(|e| format!("read sheet: {e}"))?;

    // Pull all rows into a Vec so we can look up by 1-based index.
    // Header is row 1; data starts at row 2. The row index that
    // `xlsx-peek` reports comes straight from the raw sheet, so a
    // report of "row 127" means `all_rows[126]` here.
    let all_rows: Vec<Vec<String>> = range
        .rows()
        .map(|r| r.iter().map(cell_text).collect())
        .collect();

    let header = all_rows.first().cloned().unwrap_or_default();
    println!("file: {}", path.display());
    println!("header: {:?}", header);
    println!("total rows (incl header): {}", all_rows.len());
    println!();

    for &row_1based in &targets {
        // Print 2 rows of context either side. idx is 0-based.
        let idx = row_1based.saturating_sub(1);
        let lo = idx.saturating_sub(2);
        let hi = (idx + 2).min(all_rows.len().saturating_sub(1));

        println!(
            "── row {} ──────────────────────────────────────",
            row_1based
        );
        for i in lo..=hi {
            let marker = if i == idx { ">>" } else { "  " };
            let r = all_rows.get(i).cloned().unwrap_or_default();
            println!("{marker} row {:>5}: {:?}", i + 1, r);
        }
        println!();
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// patch-recipes
// ---------------------------------------------------------------------------

fn run_patch_recipes(args: &[&str]) -> Result<(), String> {
    let [path, patches_arg] = args else {
        return Err("usage: patch-recipes <path> <row>=<amount>[,<row>=<amount>...]".to_string());
    };
    let path = Path::new(path);

    // Parse `<row>=<amount>` pairs. Row is 1-based (header is row 1).
    // Amount is a free-form string — write it verbatim as the Amount
    // cell contents. The `recipes-normalise` splitter will parse it on
    // the next run.
    let mut patches: BTreeMap<usize, String> = BTreeMap::new();
    for part in patches_arg.split(',') {
        let (row_s, val) = part
            .split_once('=')
            .ok_or_else(|| format!("bad patch {part:?}: expected <row>=<amount>"))?;
        let row: usize = row_s
            .trim()
            .parse()
            .map_err(|e| format!("bad row {row_s:?}: {e}"))?;
        patches.insert(row, val.trim().to_string());
    }

    let mut wb = open_workbook_auto(path).map_err(|e| format!("open xlsx: {e}"))?;
    let sheet = wb
        .sheet_names()
        .first()
        .cloned()
        .ok_or_else(|| "no sheets".to_string())?;
    let range = wb
        .worksheet_range(&sheet)
        .map_err(|e| format!("read sheet: {e}"))?;

    let rows: Vec<Vec<Data>> = range.rows().map(|r| r.to_vec()).collect();
    let header = rows
        .first()
        .cloned()
        .ok_or_else(|| "empty sheet".to_string())?;

    // Locate the Amount column by case-insensitive header match.
    let i_amount = header
        .iter()
        .position(|c| cell_text(c).trim().eq_ignore_ascii_case("amount"))
        .ok_or_else(|| "no 'Amount' column".to_string())?;

    let out_path = {
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "recipes".to_string());
        parent.join(format!("{stem} - patched.xlsx"))
    };
    if out_path.exists() {
        fs::remove_file(&out_path).map_err(|e| format!("remove stale output: {e}"))?;
    }

    let mut out_wb = Workbook::new();
    let ws = out_wb.add_worksheet();

    // patch-recipes has no date columns to shift, but write_data still
    // needs a format arg; the Recipes sheet has no DateTime cells so
    // this is never exercised. Build a bare format to satisfy the sig.
    let date_fmt = Format::new().set_num_format("yyyy-mm-dd");

    // Header row.
    for (col, cell) in header.iter().enumerate() {
        write_data(ws, 0, col as u16, cell, None, &date_fmt)?;
    }

    let mut applied = 0usize;
    let mut missed: Vec<usize> = Vec::new();
    for (ri, row) in rows.iter().enumerate().skip(1) {
        let r = ri as u32;
        let row_1based = ri + 1;
        let patch_for_this_row = patches.get(&row_1based);
        for (ci, cell) in row.iter().enumerate() {
            if ci == i_amount {
                if let Some(new_val) = patch_for_this_row {
                    // Write the new Amount verbatim as a string. The
                    // normaliser's splitter wants a `<number><unit>`
                    // shape, which is text (`"1 ea"`, `"33.33 ml"`).
                    ws.write_string(r, ci as u16, new_val)
                        .map_err(|e| format!("write patched amount r{r}c{ci}: {e}"))?;
                    applied += 1;
                    continue;
                }
            }
            write_data(ws, r, ci as u16, cell, None, &date_fmt)?;
        }
    }
    for &row in patches.keys() {
        if row > rows.len() || row < 2 {
            missed.push(row);
        }
    }

    out_wb
        .save(&out_path)
        .map_err(|e| format!("save xlsx: {e}"))?;
    println!(
        "wrote {}  ({} Amount cells patched; {} row targets out of range)",
        out_path.display(),
        applied,
        missed.len()
    );
    if !missed.is_empty() {
        println!("out-of-range rows: {missed:?}");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// patch-orders-recipes
// ---------------------------------------------------------------------------

/// Rewrite the Recipe cell at given 1-based row numbers in a WS orders
/// sheet. `_DROP_` as the new value means delete the row entirely —
/// used for recipes with no equivalent in the Recipes sheet (so the
/// row can never resolve to a known recipe).
///
/// Preserves the date-format attachment on Serving/Shipment Date
/// columns via the same write_data path shift-orders uses. Every
/// non-Recipe column passes through unchanged.
fn run_patch_orders_recipes(args: &[&str]) -> Result<(), String> {
    let [path, patches_arg] = args else {
        return Err(
            "usage: patch-orders-recipes <path> <row>=<new-recipe>[,<row>=<new-recipe>...]"
                .to_string(),
        );
    };
    let path = Path::new(path);

    let mut patches: BTreeMap<usize, String> = BTreeMap::new();
    for part in patches_arg.split(';') {
        // Use `;` as the top-level separator since recipe names contain
        // commas (e.g. "Rice, white, cooked"). Then split each pair on
        // the first `=`.
        let (row_s, val) = part
            .split_once('=')
            .ok_or_else(|| format!("bad patch {part:?}: expected <row>=<new-recipe>"))?;
        let row: usize = row_s
            .trim()
            .parse()
            .map_err(|e| format!("bad row {row_s:?}: {e}"))?;
        patches.insert(row, val.to_string()); // don't trim — trailing space is sometimes intentional in source
    }

    let mut wb = open_workbook_auto(path).map_err(|e| format!("open xlsx: {e}"))?;
    let sheet = wb
        .sheet_names()
        .first()
        .cloned()
        .ok_or_else(|| "no sheets".to_string())?;
    let range = wb
        .worksheet_range(&sheet)
        .map_err(|e| format!("read sheet: {e}"))?;

    let rows: Vec<Vec<Data>> = range.rows().map(|r| r.to_vec()).collect();
    let header = rows
        .first()
        .cloned()
        .ok_or_else(|| "empty sheet".to_string())?;

    let find_col = |name: &str| -> Option<usize> {
        header
            .iter()
            .position(|c| cell_text(c).trim().eq_ignore_ascii_case(name))
    };
    let i_recipe = find_col("Recipe").ok_or_else(|| "no 'Recipe' column".to_string())?;
    let i_serving = find_col("Serving Date");
    let i_shipment = find_col("Shipment Date");

    let out_path = {
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "orders".to_string());
        parent.join(format!("{stem} - fixed.xlsx"))
    };
    if out_path.exists() {
        fs::remove_file(&out_path).map_err(|e| format!("remove stale output: {e}"))?;
    }

    let mut out_wb = Workbook::new();
    let date_fmt = Format::new().set_num_format("yyyy-mm-dd");
    let ws = out_wb.add_worksheet();

    // Header row — always preserved.
    for (col, cell) in header.iter().enumerate() {
        write_data(ws, 0, col as u16, cell, None, &date_fmt)?;
    }

    let mut out_r: u32 = 1; // next output row index (0 was header)
    let mut applied = 0usize;
    let mut dropped = 0usize;
    let mut untouched_targets: Vec<usize> = Vec::new();

    for (ri, row) in rows.iter().enumerate().skip(1) {
        let row_1based = ri + 1;
        let patch_for_this_row = patches.get(&row_1based);

        if let Some(new_val) = patch_for_this_row {
            if new_val == "_DROP_" {
                // Skip the row entirely — don't advance out_r. The
                // output sheet will be shorter than the input.
                dropped += 1;
                continue;
            }
        }

        for (ci, cell) in row.iter().enumerate() {
            if ci == i_recipe {
                if let Some(new_val) = patch_for_this_row {
                    ws.write_string(out_r, ci as u16, new_val)
                        .map_err(|e| format!("write patched recipe r{out_r}c{ci}: {e}"))?;
                    applied += 1;
                    continue;
                }
            }
            // Preserve the date-format attachment for Serving/Shipment
            // Date — we're reading from the shifted file where they're
            // already Data::DateTime cells, and write_data's DateTime
            // branch now attaches the format.
            let _is_date_col = Some(ci) == i_serving || Some(ci) == i_shipment;
            write_data(ws, out_r, ci as u16, cell, None, &date_fmt)?;
        }
        out_r += 1;
    }

    for &row in patches.keys() {
        if row > rows.len() || row < 2 {
            untouched_targets.push(row);
        }
    }

    out_wb
        .save(&out_path)
        .map_err(|e| format!("save xlsx: {e}"))?;
    println!(
        "wrote {}  ({} Recipe cells patched; {} rows dropped; {} out-of-range targets)",
        out_path.display(),
        applied,
        dropped,
        untouched_targets.len()
    );
    if !untouched_targets.is_empty() {
        println!("out-of-range rows: {untouched_targets:?}");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// companies
// ---------------------------------------------------------------------------

fn run_companies(args: &[&str]) -> Result<(), String> {
    let [path] = args else {
        return Err("usage: companies <path>".to_string());
    };
    let path = Path::new(path);

    let mut wb = open_workbook_auto(path).map_err(|e| format!("open xlsx: {e}"))?;
    let sheet = wb
        .sheet_names()
        .first()
        .cloned()
        .ok_or_else(|| "no sheets".to_string())?;
    let range = wb
        .worksheet_range(&sheet)
        .map_err(|e| format!("read sheet: {e}"))?;

    let mut iter = range.rows();
    let header = iter.next().ok_or_else(|| "empty sheet".to_string())?;
    let i_customer = header
        .iter()
        .position(|c| cell_text(c).trim().eq_ignore_ascii_case("customer"))
        .ok_or_else(|| "no 'Customer' column found".to_string())?;

    // BTreeMap<lowercase_key, (original_display, count)> — sorted
    // output, case-insensitive dedup, but we keep the first-seen
    // original spelling. If the sheet has drift ("Acme" vs "ACME"),
    // the count makes it visible.
    let mut seen: BTreeMap<String, (String, u32)> = BTreeMap::new();
    for row in iter {
        let v = row.get(i_customer).map(cell_text).unwrap_or_default();
        let t = v.trim().to_string();
        if t.is_empty() {
            continue;
        }
        let key = t.to_lowercase();
        seen.entry(key)
            .and_modify(|(_, c)| *c += 1)
            .or_insert((t, 1));
    }

    println!("Distinct Customer values ({}):", seen.len());
    for (display, count) in seen.values() {
        println!("  {display}  ({count})");
    }

    // Second pass: flag spelling-drift candidates (same casefolded
    // first word, different displays). Cheap O(n²) over distinct set.
    let displays: Vec<&str> = seen.values().map(|(d, _)| d.as_str()).collect();
    let mut drift_pairs: Vec<(String, String)> = Vec::new();
    for (i, a) in displays.iter().enumerate() {
        for b in displays.iter().skip(i + 1) {
            let fa = a.split_whitespace().next().unwrap_or("").to_lowercase();
            let fb = b.split_whitespace().next().unwrap_or("").to_lowercase();
            if !fa.is_empty() && fa == fb && a != b {
                drift_pairs.push((a.to_string(), b.to_string()));
            }
        }
    }
    if !drift_pairs.is_empty() {
        println!();
        println!("Possible spelling drift (same first word):");
        for (a, b) in &drift_pairs {
            println!("  {a:?}  vs  {b:?}");
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// shift-orders
// ---------------------------------------------------------------------------

fn run_shift_orders(args: &[&str]) -> Result<(), String> {
    let [path, target_monday] = args else {
        return Err("usage: shift-orders <path> <target-monday-YYYY-MM-DD>".to_string());
    };
    let path = Path::new(path);
    let target = NaiveDate::parse_from_str(target_monday, "%Y-%m-%d")
        .map_err(|e| format!("bad target date {target_monday:?}: {e}"))?;
    if target.weekday() != Weekday::Mon {
        return Err(format!(
            "target date {target} is a {:?}; must be a Monday",
            target.weekday()
        ));
    }

    let mut wb = open_workbook_auto(path).map_err(|e| format!("open xlsx: {e}"))?;
    let sheet = wb
        .sheet_names()
        .first()
        .cloned()
        .ok_or_else(|| "no sheets".to_string())?;
    let range = wb
        .worksheet_range(&sheet)
        .map_err(|e| format!("read sheet: {e}"))?;

    let rows: Vec<Vec<Data>> = range.rows().map(|r| r.to_vec()).collect();
    let header = rows
        .first()
        .cloned()
        .ok_or_else(|| "empty sheet".to_string())?;

    // Locate the two date columns by case-insensitive header match.
    let find_col = |name: &str| -> Option<usize> {
        header
            .iter()
            .position(|c| cell_text(c).trim().eq_ignore_ascii_case(name))
    };
    let i_serving =
        find_col("Serving Date").ok_or_else(|| "no 'Serving Date' column".to_string())?;
    let i_shipment =
        find_col("Shipment Date").ok_or_else(|| "no 'Shipment Date' column".to_string())?;

    // Find the earliest Serving Date across all rows. That becomes
    // our anchor — target_monday is where it should land.
    let mut earliest: Option<NaiveDate> = None;
    for row in rows.iter().skip(1) {
        if let Some(d) = row.get(i_serving).and_then(data_to_date) {
            earliest = Some(match earliest {
                None => d,
                Some(prev) => prev.min(d),
            });
        }
    }
    let anchor = earliest.ok_or_else(|| "no parseable Serving Date in sheet".to_string())?;

    // We want to preserve weekday-of-week, so snap anchor back to its
    // Monday, then compute delta = target_monday - anchor_monday. Any
    // date in the sheet shifts by the same delta, preserving its
    // within-week offset.
    let anchor_mon = anchor - Duration::days(anchor.weekday().num_days_from_monday() as i64);
    let delta = target - anchor_mon;
    println!(
        "earliest Serving Date in sheet: {}  (its Monday: {})",
        anchor, anchor_mon
    );
    println!("target Monday:                   {}", target);
    println!("delta applied to every date:     {} days", delta.num_days());

    let out_path = {
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "orders".to_string());
        parent.join(format!("{stem} - shifted.xlsx"))
    };
    if out_path.exists() {
        fs::remove_file(&out_path).map_err(|e| format!("remove stale output: {e}"))?;
    }

    let mut out_wb = Workbook::new();
    // Date format — without this, `write_datetime` lays the cell down
    // as a bare number and calamine reads it back as `Data::Float`, not
    // `Data::DateTime`. The orders importer's `coerce_cell` only turns
    // `Data::DateTime` / `Data::DateTimeIso` into `Cell::Date`; a plain
    // float becomes `Cell::Number` and `require_iso_date` rejects.
    // Attaching an ISO-date number format makes calamine tag the cell
    // as a DateTime on read.
    let date_fmt = Format::new().set_num_format("yyyy-mm-dd");
    let ws = out_wb.add_worksheet();

    // Header row.
    for (col, cell) in header.iter().enumerate() {
        write_data(ws, 0, col as u16, cell, None, &date_fmt)?;
    }

    let mut shifted = 0usize;
    let mut unparseable_dates = 0usize;
    for (ri, row) in rows.iter().enumerate().skip(1) {
        let r = ri as u32;
        for (ci, cell) in row.iter().enumerate() {
            let date_override = if ci == i_serving || ci == i_shipment {
                match data_to_date(cell) {
                    Some(d) => Some(d + delta),
                    None => {
                        if !matches!(cell, Data::Empty) {
                            unparseable_dates += 1;
                        }
                        None
                    }
                }
            } else {
                None
            };
            write_data(ws, r, ci as u16, cell, date_override, &date_fmt)?;
        }
        shifted += 1;
    }

    out_wb
        .save(&out_path)
        .map_err(|e| format!("save xlsx: {e}"))?;
    println!(
        "wrote {}  ({} data rows; {} unparseable date cells left as-is)",
        out_path.display(),
        shifted,
        unparseable_dates
    );
    let _ = PathBuf::from(&out_path); // suppress unused warning on some toolchains
    Ok(())
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// Try to coerce a calamine `Data` cell into a `NaiveDate`. Supports:
///   - `Data::DateTime` (Excel serial → chrono via calamine's helper)
///   - `Data::DateTimeIso("YYYY-MM-DD[Tetc]")`
///   - `Data::String("YYYY-MM-DD")` / `"M/D/YYYY"` / `"M/D/YY"`
///
/// Returns None for empty / unparseable cells so the caller can decide
/// (shift-orders leaves them untouched).
fn data_to_date(d: &Data) -> Option<NaiveDate> {
    match d {
        Data::DateTime(dt) => dt.as_datetime().map(|ndt| ndt.date()),
        Data::DateTimeIso(s) => {
            // Try pure date first, then full datetime.
            NaiveDate::parse_from_str(s, "%Y-%m-%d").ok().or_else(|| {
                chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S")
                    .ok()
                    .map(|dt| dt.date())
            })
        }
        Data::String(s) => parse_date_string(s.trim()),
        Data::Float(f) => {
            // Some sheets store dates as plain numbers (serials). Treat
            // integral floats > 20000 (post-1954) as date serials.
            if f.fract() == 0.0 && *f > 20000.0 && *f < 80000.0 {
                excel_serial_to_date(*f as i64)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn parse_date_string(s: &str) -> Option<NaiveDate> {
    for fmt in &[
        "%Y-%m-%d",
        "%m/%d/%Y",
        "%-m/%-d/%Y",
        "%m/%d/%y",
        "%-m/%-d/%y",
    ] {
        if let Ok(d) = NaiveDate::parse_from_str(s, fmt) {
            return Some(d);
        }
    }
    None
}

/// Excel's epoch is 1899-12-30 (accounting for the 1900 leap-year bug).
fn excel_serial_to_date(serial: i64) -> Option<NaiveDate> {
    let epoch = NaiveDate::from_ymd_opt(1899, 12, 30)?;
    epoch.checked_add_signed(Duration::days(serial))
}

/// Write a calamine `Data` cell into a `rust_xlsxwriter` worksheet,
/// optionally overriding the date value (for date-shift). Preserves
/// cell types where possible: numbers stay numbers, bools stay bools,
/// dates stay dates. Empty → skipped (xlsx writer defaults to blank).
fn write_data(
    ws: &mut rust_xlsxwriter::Worksheet,
    row: u32,
    col: u16,
    cell: &Data,
    date_override: Option<NaiveDate>,
    date_fmt: &Format,
) -> Result<(), String> {
    if let Some(d) = date_override {
        let ex = ExcelDateTime::from_ymd(d.year() as u16, d.month() as u8, d.day() as u8)
            .map_err(|e| format!("date {d}: {e}"))?;
        // Attach a date number-format. Without this, calamine reads
        // the cell as `Data::Float(<serial>)` and the orders importer's
        // `coerce_cell` turns it into `Cell::Number` → `require_iso_date`
        // rejects. With the format, calamine tags it as `Data::DateTime`.
        ws.write_datetime_with_format(row, col, &ex, date_fmt)
            .map_err(|e| format!("write date r{row}c{col}: {e}"))?;
        return Ok(());
    }
    match cell {
        Data::Empty | Data::Error(_) => Ok(()),
        Data::String(s) => ws
            .write_string(row, col, s)
            .map(|_| ())
            .map_err(|e| format!("write string r{row}c{col}: {e}")),
        Data::Float(f) => ws
            .write_number(row, col, *f)
            .map(|_| ())
            .map_err(|e| format!("write number r{row}c{col}: {e}")),
        Data::Int(i) => ws
            .write_number(row, col, *i as f64)
            .map(|_| ())
            .map_err(|e| format!("write int r{row}c{col}: {e}")),
        Data::Bool(b) => ws
            .write_boolean(row, col, *b)
            .map(|_| ())
            .map_err(|e| format!("write bool r{row}c{col}: {e}")),
        Data::DateTime(dt) => {
            if let Some(ndt) = dt.as_datetime() {
                let d = ndt.date();
                let ex = ExcelDateTime::from_ymd(d.year() as u16, d.month() as u8, d.day() as u8)
                    .map_err(|e| format!("date {d}: {e}"))?;
                // Same reason as the override branch — attach the
                // date format so calamine round-trips as DateTime.
                ws.write_datetime_with_format(row, col, &ex, date_fmt)
                    .map(|_| ())
                    .map_err(|e| format!("write datetime r{row}c{col}: {e}"))
            } else {
                Ok(())
            }
        }
        Data::DateTimeIso(s) | Data::DurationIso(s) => ws
            .write_string(row, col, s)
            .map(|_| ())
            .map_err(|e| format!("write iso r{row}c{col}: {e}")),
    }
}

/// Flatten a calamine `Data` to a readable string. Mirrors
/// `recipes-normalise.rs::cell_text` so inspect-recipes output matches
/// what the normaliser saw.
fn cell_text(c: &Data) -> String {
    match c {
        Data::String(s) => s.to_string(),
        Data::Float(f) => {
            if f.fract() == 0.0 && f.is_finite() {
                format!("{}", *f as i64)
            } else {
                format!("{f}")
            }
        }
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => b.to_string(),
        Data::DateTime(d) => d.to_string(),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.to_string(),
        Data::Error(_) | Data::Empty => String::new(),
    }
}

// ---------------------------------------------------------------------------
// map-orders-recipes
//
// Maps each distinct Recipe name in an orders workbook onto the matching name
// in a recipes workbook, so the orders import stops rejecting rows over
// spacing, capitalisation or small typos. Decisions are printed; anything
// unmapped is left alone and listed.
//
// Matching, in order:
//   exact        already in the recipe sheet; no change
//   normalised   equal after collapsing whitespace and lowercasing
//   fuzzy        Levenshtein distance <= max(2, len/8), and the best candidate
//                is strictly closer than the second best (no ties)
//   unmapped     nothing acceptable; left as-is
// Writes `<stem> - fixed.xlsx` beside the orders file, via patch-orders-recipes.
// ---------------------------------------------------------------------------

fn norm_name(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// First sheet's rows plus the index of its `Recipe` column.
fn load_recipe_column(path: &Path) -> Result<(Vec<Vec<Data>>, usize), String> {
    let mut wb = open_workbook_auto(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let sheet = wb
        .sheet_names()
        .first()
        .cloned()
        .ok_or_else(|| "no sheets".to_string())?;
    let range = wb
        .worksheet_range(&sheet)
        .map_err(|e| format!("read sheet: {e}"))?;
    let rows: Vec<Vec<Data>> = range.rows().map(|r| r.to_vec()).collect();
    let header = rows.first().ok_or_else(|| "empty sheet".to_string())?;
    let col = header
        .iter()
        .position(|c| cell_text(c).trim().eq_ignore_ascii_case("Recipe"))
        .ok_or_else(|| format!("no 'Recipe' column in {}", path.display()))?;
    Ok((rows, col))
}

fn run_map_orders_recipes(args: &[&str]) -> Result<(), String> {
    let [orders_arg, recipes_arg] = args else {
        return Err("usage: map-orders-recipes <orders.xlsx> <recipes.xlsx>".to_string());
    };
    let orders_path = Path::new(orders_arg);

    let (recipe_rows, r_col) = load_recipe_column(Path::new(recipes_arg))?;
    let mut targets: BTreeSet<String> = BTreeSet::new();
    let mut by_norm: BTreeMap<String, String> = BTreeMap::new();
    for row in recipe_rows.iter().skip(1) {
        let Some(cell) = row.get(r_col) else { continue };
        let name = cell_text(cell);
        if name.trim().is_empty() {
            continue;
        }
        by_norm
            .entry(norm_name(&name))
            .or_insert_with(|| name.clone());
        targets.insert(name);
    }

    let (order_rows, o_col) = load_recipe_column(orders_path)?;
    // distinct orders names -> the 1-based rows that use them
    let mut uses: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (ri, row) in order_rows.iter().enumerate().skip(1) {
        let Some(cell) = row.get(o_col) else { continue };
        let name = cell_text(cell);
        if name.trim().is_empty() {
            continue;
        }
        uses.entry(name).or_default().push(ri + 1);
    }

    // Decide a target for each distinct orders name.
    let mut decisions: BTreeMap<String, (String, &'static str)> = BTreeMap::new();
    let mut unmapped: Vec<String> = Vec::new();
    for name in uses.keys() {
        if targets.contains(name) {
            decisions.insert(name.clone(), (name.clone(), "exact"));
            continue;
        }
        let key = norm_name(name);
        if let Some(t) = by_norm.get(&key) {
            decisions.insert(name.clone(), (t.clone(), "normalised"));
            continue;
        }
        // Fuzzy: best and second-best distances over distinct normalised targets.
        // Digits must match exactly: "12 portions" and "17 portions" are
        // different products, not a typo.
        let digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
        let key_digits = digits(&key);
        let mut scored: Vec<(usize, &String)> = by_norm
            .iter()
            .filter(|(k, _)| digits(k) == key_digits)
            .map(|(k, orig)| (levenshtein(&key, k), orig))
            .collect();
        scored.sort_by_key(|(d, _)| *d);
        let limit = 2.max(key.chars().count() / 8);
        match scored.as_slice() {
            [(d, t), rest @ ..] if *d <= limit && rest.first().map_or(true, |(d2, _)| d2 > d) => {
                decisions.insert(name.clone(), ((*t).clone(), "fuzzy"));
            }
            _ => unmapped.push(name.clone()),
        }
    }

    println!("{:<40} {:<11} target", "orders name", "decision");
    let mut patches: Vec<String> = Vec::new();
    for (name, rows) in &uses {
        match decisions.get(name) {
            Some((target, how)) => {
                println!("{:<40} {:<11} {:?}", format!("{name:?}"), how, target);
                if *how != "exact" {
                    for r in rows {
                        patches.push(format!("{r}={target}"));
                    }
                }
            }
            None => println!("{:<40} {:<11} (no match)", format!("{name:?}"), "unmapped"),
        }
    }

    if patches.is_empty() {
        println!("nothing to map");
    } else {
        // Hand the row patches to the existing writer. `;` separates pairs
        // because recipe names can contain commas.
        let arg = patches.join(";");
        run_patch_orders_recipes(&[orders_arg, arg.as_str()])?;
    }
    if !unmapped.is_empty() {
        println!("unmapped ({}): {}", unmapped.len(), unmapped.join(" | "));
    }
    Ok(())
}
