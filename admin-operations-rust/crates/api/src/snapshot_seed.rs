//! `api seed-snapshot` — load the production snapshot into this
//! database. One-off tool for the initial production seed. It never runs at
//! startup. The mapping decisions are written up in
//! `docs/migration/snapshot-seed.md`; read that before changing behaviour.
//!
//! The run is all-or-nothing: every insert happens in one transaction, and
//! `dry_run` rolls it back after counting. It refuses to run if the target
//! already holds companies, recipes, ingredients, or orders.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashMap, HashSet},
};

use anyhow::{anyhow, bail, Context, Result};
use chrono::NaiveDate;
use excel::meals::{canonicalize, CanonResult};
use sqlx::{PgPool, Postgres};
use uuid::Uuid;

#[derive(Debug, Default)]
pub struct Report {
    pub companies: usize,
    pub recipes: usize,
    pub ingredients: usize,
    pub recipe_ingredients: usize,
    pub orders: usize,
    /// Skips, merges, rounding, and unit fixes, one line each.
    pub notes: Vec<String>,
}

/// Everything read from the snapshot, untouched.
struct Snapshot {
    companies: Vec<(i64, String)>,
    recipes: Vec<(i64, String)>,
    ingredients: Vec<(i64, String)>,
    lines: Vec<(i64, i64, f64, String)>,
    week_ids: HashSet<i64>,
    orders: Vec<SnapshotOrder>,
}

#[derive(sqlx::FromRow)]
struct SnapshotOrder {
    id: i64,
    week_id: Option<i64>,
    company_id: Option<i64>,
    recipe_id: Option<i64>,
    serving_date: Option<String>,
    shipment_date: Option<String>,
    meal_type: Option<String>,
    day: Option<i64>,
    quantity_ordered: Option<f64>,
    portion_multiplier: Option<f64>,
    client_note: Option<String>,
    frozen: Option<i64>,
    chilled: Option<i64>,
}

/// The mapped rows, ready to insert. Built without touching Postgres.
struct Plan {
    companies: Vec<(Uuid, String)>,
    recipes: Vec<(Uuid, String)>,
    ingredients: Vec<(Uuid, String)>,
    lines: Vec<Line>,
    orders: Vec<NewOrder>,
    notes: Vec<String>,
}

struct Line {
    recipe: Uuid,
    ingredient: Uuid,
    amount: f64,
    unit: String,
}

struct NewOrder {
    id: Uuid,
    company: Uuid,
    recipe: Uuid,
    meal: &'static str,
    amount: f64,
    portion: f64,
    day: i32,
    serving: NaiveDate,
    shipment: NaiveDate,
    frozen: bool,
    chilled: bool,
    client: Option<String>,
}

pub async fn run(pool: &PgPool, dry_run: bool) -> Result<Report> {
    let snapshot = read_snapshot(pool).await?;
    let plan = build_plan(&snapshot)?;
    preflight(pool).await?;

    let mut tx = pool.begin().await?;
    insert_plan(&mut tx, &plan).await?;
    // The staging copy is customer data. Drop it in the same transaction as
    // the inserts, so a committed load leaves nothing behind.
    sqlx::query("DROP SCHEMA snapshot CASCADE")
        .execute(&mut *tx)
        .await?;
    let report = plan.report();
    if dry_run {
        tx.rollback().await?;
    } else {
        tx.commit().await?;
    }
    Ok(report)
}

/// Reads the staging schema `snapshot`, which `scripts/up.sh` (or the
/// operator, for production) loads from the generated SQL file. See
/// `docs/migration/snapshot-seed.md`.
async fn read_snapshot(pool: &PgPool) -> Result<Snapshot> {
    let loaded: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM information_schema.tables \
         WHERE table_schema = 'snapshot' AND table_name = 'orders')",
    )
    .fetch_one(pool)
    .await?;
    if !loaded {
        bail!(
            "no snapshot schema in the database. Load the generated SQL file first: \
             psql \"$DATABASE_URL\" -v ON_ERROR_STOP=1 -f <prod-snapshot.sql>"
        );
    }

    let companies: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, name FROM snapshot.company ORDER BY id")
            .fetch_all(pool)
            .await?;
    let recipes: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, name FROM snapshot.recipe ORDER BY id")
            .fetch_all(pool)
            .await?;
    let ingredients: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, name FROM snapshot.ingredient ORDER BY id")
            .fetch_all(pool)
            .await?;
    let lines: Vec<(i64, i64, f64, String)> = sqlx::query_as(
        "SELECT recipe_id, ingredient_id, amount, unit \
         FROM snapshot.recipe_ingredient ORDER BY recipe_id, ingredient_id",
    )
    .fetch_all(pool)
    .await?;
    let week_ids: HashSet<i64> = sqlx::query_as::<_, (i64,)>("SELECT id FROM snapshot.week")
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(|(id,)| id)
        .collect();
    let orders: Vec<SnapshotOrder> = sqlx::query_as(
        "SELECT id, week_id, company_id, recipe_id, serving_date, shipment_date, \
                meal_type, day, quantity_ordered, portion_multiplier, client_note, \
                frozen, chilled \
         FROM snapshot.orders ORDER BY id",
    )
    .fetch_all(pool)
    .await?;

    Ok(Snapshot {
        companies,
        recipes,
        ingredients,
        lines,
        week_ids,
        orders,
    })
}

/// Pure mapping: snapshot rows in, target rows out. Every judgement call that
/// changes a value or drops a row pushes a note.
fn build_plan(snapshot: &Snapshot) -> Result<Plan> {
    let mut notes = Vec::new();

    // Orders that point at a week the snapshot still has. Used to score
    // which snapshot recipe id to keep when names collide.
    let live_orders: Vec<&SnapshotOrder> = snapshot
        .orders
        .iter()
        .filter(|o| o.week_id.is_some_and(|w| snapshot.week_ids.contains(&w)))
        .collect();
    let order_refs = count_by(live_orders.iter().filter_map(|o| o.recipe_id));
    let line_refs = count_by(snapshot.lines.iter().map(|l| l.0));

    // Companies: keep every row, trimmed.
    let mut company_uuid: HashMap<i64, Uuid> = HashMap::new();
    let mut companies = Vec::new();
    for (id, raw) in &snapshot.companies {
        let name = trimmed(raw, &mut notes, "company", *id);
        let u = Uuid::new_v4();
        company_uuid.insert(*id, u);
        companies.push((u, name));
    }

    // Recipes: group by trimmed name. Snapshot has twins that differ only by
    // whitespace (e.g. "apple" and "apple "). The name is unique here, so one
    // snapshot id wins: the one with most live orders, then most lines, then a
    // clean name, then lowest id.
    let recipe_name: HashMap<i64, &str> = snapshot
        .recipes
        .iter()
        .map(|(id, n)| (*id, n.as_str()))
        .collect();
    let mut recipe_key: HashMap<i64, String> = HashMap::new();
    let mut groups: BTreeMap<String, Vec<i64>> = BTreeMap::new();
    for (id, raw) in &snapshot.recipes {
        let key = raw.trim();
        if key.is_empty() {
            notes.push(format!("recipe {id}: empty name, skipped"));
            continue;
        }
        recipe_key.insert(*id, key.to_string());
        groups.entry(key.to_string()).or_default().push(*id);
    }
    let mut canonical_recipe: HashMap<String, i64> = HashMap::new();
    let mut recipe_uuid: HashMap<String, Uuid> = HashMap::new();
    let mut recipes = Vec::new();
    for (key, ids) in &groups {
        let canon = ids
            .iter()
            .copied()
            .max_by_key(|id| {
                (
                    order_refs.get(id).copied().unwrap_or(0),
                    line_refs.get(id).copied().unwrap_or(0),
                    recipe_name.get(id).copied() == Some(key.as_str()),
                    Reverse(*id),
                )
            })
            .expect("group is non-empty");
        if ids.len() > 1 {
            let merged: Vec<i64> = ids.iter().copied().filter(|i| *i != canon).collect();
            notes.push(format!(
                "recipe {key:?}: snapshot ids {ids:?} share this name; kept {canon}, merged {merged:?}"
            ));
        }
        let u = Uuid::new_v4();
        canonical_recipe.insert(key.clone(), canon);
        recipe_uuid.insert(key.clone(), u);
        recipes.push((u, key.clone()));
    }

    // Ingredients: group by trimmed name. No priority needed.
    let mut ingredient_key: HashMap<i64, String> = HashMap::new();
    let mut ingredient_uuid: HashMap<String, Uuid> = HashMap::new();
    let mut ingredients = Vec::new();
    for (id, raw) in &snapshot.ingredients {
        let key = raw.trim();
        if key.is_empty() {
            notes.push(format!("ingredient {id}: empty name, skipped"));
            continue;
        }
        if ingredient_uuid.contains_key(key) {
            notes.push(format!(
                "ingredient {key:?}: snapshot id {id} merged into existing name"
            ));
        } else {
            let u = Uuid::new_v4();
            ingredient_uuid.insert(key.to_string(), u);
            ingredients.push((u, key.to_string()));
        }
        ingredient_key.insert(*id, key.to_string());
    }

    // Recipe lines. Canonical recipe's lines go first, so on a collision
    // (same recipe name and ingredient name) they win over the twin's line.
    let is_canon = |rid: i64| {
        recipe_key
            .get(&rid)
            .and_then(|k| canonical_recipe.get(k))
            .is_some_and(|c| *c == rid)
    };
    let mut ordered_lines: Vec<&(i64, i64, f64, String)> = snapshot.lines.iter().collect();
    ordered_lines.sort_by_key(|l| !is_canon(l.0));

    let mut lines: Vec<Line> = Vec::new();
    let mut seen: HashMap<(Uuid, Uuid), (f64, String)> = HashMap::new();
    let (mut orphan_lines, mut zero_lines, mut blank_units) = (0usize, 0usize, 0usize);
    let (mut dup_same, mut dup_conflict, mut rounded_amounts) = (0usize, 0usize, 0usize);
    for (rid, iid, amount, unit) in ordered_lines {
        let (Some(rk), Some(ik)) = (recipe_key.get(rid), ingredient_key.get(iid)) else {
            orphan_lines += 1;
            continue;
        };
        if amount.is_nan() || *amount <= 0.0 {
            zero_lines += 1;
            notes.push(format!(
                "recipe_ingredient ({rid},{iid}): amount {amount} is not > 0, skipped"
            ));
            continue;
        }
        let unit = match unit.trim() {
            "" | "unit" => {
                blank_units += 1;
                String::new()
            }
            u => u.to_string(),
        };
        let amount_r = round_to(*amount, 3);
        if (amount_r - amount).abs() > 1e-9 {
            rounded_amounts += 1;
        }
        let pair = (recipe_uuid[rk], ingredient_uuid[ik]);
        match seen.get(&pair) {
            Some((a, u)) if (a - amount_r).abs() < 1e-9 && *u == unit => dup_same += 1,
            Some((a, u)) => {
                dup_conflict += 1;
                notes.push(format!(
                    "recipe {rk:?} / ingredient {ik:?}: line ({rid},{iid}) {amount_r} {unit:?} dropped; kept {a} {u:?} from canonical recipe"
                ));
            }
            None => {
                seen.insert(pair, (amount_r, unit.clone()));
                lines.push(Line {
                    recipe: pair.0,
                    ingredient: pair.1,
                    amount: amount_r,
                    unit,
                });
            }
        }
    }

    // Orders: only rows whose week, recipe and company survive.
    let (mut orphan_week, mut orphan_recipe) = (0usize, 0usize);
    let mut changed_meals: HashSet<String> = HashSet::new();
    let mut orders = Vec::new();
    let mut rounded_portions = 0usize;
    for o in &snapshot.orders {
        if !o.week_id.is_some_and(|w| snapshot.week_ids.contains(&w)) {
            orphan_week += 1;
            continue;
        }
        let Some(recipe) = o
            .recipe_id
            .and_then(|r| recipe_key.get(&r))
            .and_then(|k| recipe_uuid.get(k))
            .copied()
        else {
            orphan_recipe += 1;
            continue;
        };
        let company = o
            .company_id
            .and_then(|c| company_uuid.get(&c))
            .copied()
            .ok_or_else(|| anyhow!("order {}: company missing", o.id))?;

        let raw_meal = o.meal_type.as_deref().unwrap_or("");
        let meal = match canonicalize(raw_meal) {
            CanonResult::Canonical {
                value, original, ..
            } => {
                if original != value {
                    changed_meals.insert(original.to_string());
                }
                value
            }
            CanonResult::Unknown => bail!("order {}: unknown meal_type {raw_meal:?}", o.id),
        };

        let day = o
            .day
            .ok_or_else(|| anyhow!("order {}: day is NULL", o.id))?;
        if !(1..=7).contains(&day) {
            bail!("order {}: day {day} outside 1..=7", o.id);
        }
        let qty = o
            .quantity_ordered
            .ok_or_else(|| anyhow!("order {}: quantity is NULL", o.id))?;
        if qty.is_nan() || qty <= 0.0 {
            bail!("order {}: quantity {qty} is not > 0", o.id);
        }
        let portion_raw = o
            .portion_multiplier
            .ok_or_else(|| anyhow!("order {}: portion_multiplier is NULL", o.id))?;
        let portion = round_to(portion_raw, 2);
        if (portion - portion_raw).abs() > 1e-9 {
            rounded_portions += 1;
        }
        let serving = parse_date(o.serving_date.as_deref(), o.id, "serving_date")?;
        let shipment = parse_date(o.shipment_date.as_deref(), o.id, "shipment_date")?;
        if shipment > serving {
            bail!(
                "order {}: shipment {shipment} is after serving {serving}",
                o.id
            );
        }

        orders.push(NewOrder {
            id: Uuid::new_v4(),
            company,
            recipe,
            meal,
            amount: round_to(qty, 2),
            portion,
            day: day as i32,
            serving,
            shipment,
            frozen: o.frozen.unwrap_or(0) != 0,
            chilled: o.chilled.unwrap_or(0) != 0,
            client: o.client_note.clone(),
        });
    }

    let mut changed_meals: Vec<String> = changed_meals.into_iter().collect();
    changed_meals.sort();
    for raw in changed_meals {
        notes.push(format!("meal_type {raw:?}: normalised to canonical form"));
    }
    if orphan_week > 0 {
        notes.push(format!(
            "orders: {orphan_week} skipped; their week is not in the snapshot"
        ));
    }
    if orphan_recipe > 0 {
        notes.push(format!(
            "orders: {orphan_recipe} skipped; their recipe is not in the snapshot"
        ));
    }
    if orphan_lines > 0 {
        notes.push(format!(
            "recipe_ingredient: {orphan_lines} skipped; recipe or ingredient is missing or nameless"
        ));
    }
    if zero_lines > 0 {
        notes.push(format!(
            "recipe_ingredient: {zero_lines} skipped; amount not > 0"
        ));
    }
    if blank_units > 0 {
        notes.push(format!(
            "recipe_ingredient: {blank_units} lines have a blank or placeholder unit; stored as ''"
        ));
    }
    if dup_same > 0 {
        notes.push(format!(
            "recipe_ingredient: {dup_same} duplicate lines identical to a kept line; merged"
        ));
    }
    if dup_conflict > 0 {
        notes.push(format!(
            "recipe_ingredient: {dup_conflict} conflicting duplicate lines dropped (see above)"
        ));
    }
    if rounded_amounts > 0 {
        notes.push(format!(
            "recipe_ingredient: {rounded_amounts} amounts rounded to 3 decimal places"
        ));
    }
    if rounded_portions > 0 {
        notes.push(format!(
            "orders: {rounded_portions} portion_multiplier values rounded to 2 decimal places"
        ));
    }

    Ok(Plan {
        companies,
        recipes,
        ingredients,
        lines,
        orders,
        notes,
    })
}

impl Plan {
    fn report(&self) -> Report {
        Report {
            companies: self.companies.len(),
            recipes: self.recipes.len(),
            ingredients: self.ingredients.len(),
            recipe_ingredients: self.lines.len(),
            orders: self.orders.len(),
            notes: self.notes.clone(),
        }
    }
}

async fn preflight(pool: &PgPool) -> Result<()> {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM company) + (SELECT count(*) FROM recipe) \
              + (SELECT count(*) FROM ingredient) + (SELECT count(*) FROM \"order\")",
    )
    .fetch_one(pool)
    .await?;
    if n != 0 {
        bail!(
            "target already holds {n} company/recipe/ingredient/order rows; \
             refusing to seed. Reset the database first."
        );
    }
    Ok(())
}

async fn insert_plan(tx: &mut sqlx::Transaction<'_, Postgres>, plan: &Plan) -> Result<()> {
    for (id, name) in &plan.companies {
        sqlx::query("INSERT INTO company (id, name, active) VALUES ($1, $2, true)")
            .bind(*id)
            .bind(name.as_str())
            .execute(&mut **tx)
            .await?;
    }
    for (id, name) in &plan.recipes {
        sqlx::query("INSERT INTO recipe (id, name, active) VALUES ($1, $2, true)")
            .bind(*id)
            .bind(name.as_str())
            .execute(&mut **tx)
            .await?;
    }
    for (id, name) in &plan.ingredients {
        sqlx::query("INSERT INTO ingredient (id, name, active) VALUES ($1, $2, true)")
            .bind(*id)
            .bind(name.as_str())
            .execute(&mut **tx)
            .await?;
    }
    for l in &plan.lines {
        sqlx::query(
            "INSERT INTO recipe_ingredient (recipe_id, ingredient_id, amount, unit) \
             VALUES ($1, $2, $3::text::numeric, $4)",
        )
        .bind(l.recipe)
        .bind(l.ingredient)
        .bind(format!("{:.3}", l.amount))
        .bind(l.unit.as_str())
        .execute(&mut **tx)
        .await?;
    }
    for o in &plan.orders {
        sqlx::query(
            "INSERT INTO \"order\" (id, company_id, recipe_id, order_source, status, \
                 meal_category, amount, serving_date, shipment_date, frozen, chilled, \
                 recurring, client, portion_size, day) \
             VALUES ($1, $2, $3, 'excel_import', 'pending', $4, $5::text::numeric, $6, $7, \
                 $8, $9, false, $10, $11::text::numeric, $12)",
        )
        .bind(o.id)
        .bind(o.company)
        .bind(o.recipe)
        .bind(o.meal)
        .bind(format!("{:.2}", o.amount))
        .bind(o.serving)
        .bind(o.shipment)
        .bind(o.frozen)
        .bind(o.chilled)
        .bind(o.client.as_deref())
        .bind(format!("{:.2}", o.portion))
        .bind(o.day)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

fn count_by(items: impl Iterator<Item = i64>) -> HashMap<i64, usize> {
    let mut m = HashMap::new();
    for i in items {
        *m.entry(i).or_insert(0) += 1;
    }
    m
}

fn trimmed(raw: &str, notes: &mut Vec<String>, table: &str, id: i64) -> String {
    let t = raw.trim();
    if t != raw {
        notes.push(format!("{table} {id}: trimmed whitespace from {raw:?}"));
    }
    t.to_string()
}

fn round_to(x: f64, dp: i32) -> f64 {
    let m = 10f64.powi(dp);
    (x * m).round() / m
}

fn parse_date(raw: Option<&str>, id: i64, field: &str) -> Result<NaiveDate> {
    let s = raw.ok_or_else(|| anyhow!("order {id}: {field} is NULL"))?;
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
        .with_context(|| format!("order {id}: {field} {s:?} is not YYYY-MM-DD"))
}
