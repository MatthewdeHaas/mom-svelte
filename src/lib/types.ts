// =============================================================
// Meals on the Move — Domain Types
// Derived directly from the PostgreSQL schema.
//
// Conventions:
//   - Base types mirror table rows exactly (what pg returns)
//   - WithX suffixes add joined relations for query results
//   - Insert/Update types omit server-generated fields
// =============================================================

// Replace the listed fields of a generated wire type with app-side types.
type Narrow<T, R> = Omit<T, keyof R> & R;

// -------------------------------------------------------------
// PRIMITIVES
// -------------------------------------------------------------

export type OrderSource = 'admin_manual' | 'excel_import' | 'client_portal';
export type OrderStatus = 'pending' | 'confirmed' | 'fulfilled' | 'cancelled';
export type DayOfWeek = 'monday' | 'tuesday' | 'wednesday' | 'thursday' | 'friday' | 'saturday' | 'sunday';
export type UserRole = 'admin' | 'client';

// -------------------------------------------------------------
// ALLERGEN
// -------------------------------------------------------------

export interface Allergen {
  id: string;
  name: string;
}

export type InsertAllergen = Omit<Allergen, 'id'>;

// -------------------------------------------------------------
// COMPANY
// -------------------------------------------------------------

export interface Company {
  id: string;
  name: string;
  contact_email: string | null;
  phone: string | null;
  shipping_address: string | null;
  active: boolean;
  created_at: Date;
}

export interface InsertCompany {
  name: string;
  contact_email?: string | null;
  phone?: string | null;
  shipping_address?: string | null;
  active?: boolean;
}
export type UpdateCompany = Partial<InsertCompany>;

// -------------------------------------------------------------
// USER
// -------------------------------------------------------------

export interface User {
  id: string;           // Better Auth string UUID
  company_id: string | null;
  email: string;
  name: string;
  role: UserRole;
  created_at: Date;
}

// Users are owned by Better Auth — no InsertUser type.
// Mutations go through Better Auth APIs, not raw SQL.

export interface UserWithCompany extends User {
  company: Company | null;
}

// -------------------------------------------------------------
// INGREDIENT
// -------------------------------------------------------------

export interface Ingredient {
  id: string;
  name: string;
  active: boolean;
  cost_per_unit: number | null;
}

export interface InsertIngredient {
  name: string;
  active?: boolean;
}
export type UpdateIngredient = Partial<InsertIngredient> & { cost_per_unit?: number | null };

export interface IngredientWithAllergens extends Ingredient {
  allergen: Allergen[];
}

// -------------------------------------------------------------
// RECIPE
// Wire types are generated from crates/db (see src/lib/generated).
// The BFF converts ISO date strings to Date (isoToDate in
// _rust-dispatch.ts), so the app-side shape keeps Date.
// -------------------------------------------------------------

import type { Recipe as GeneratedRecipe } from './generated/Recipe';
import type { RecipeWithIngredients as GeneratedRecipeWithIngredients } from './generated/RecipeWithIngredients';

export type Recipe = Narrow<GeneratedRecipe, { created_at: Date }>;

export type { InsertRecipe } from './generated/InsertRecipe';
export type { UpdateRecipe } from './generated/UpdateRecipe';
export type { RecipeIngredient } from './generated/RecipeIngredient';

export type RecipeWithIngredients = Narrow<GeneratedRecipeWithIngredients, { created_at: Date }>;

// -------------------------------------------------------------
// MENU
// -------------------------------------------------------------

export interface Menu {
  id: string;
  name: string;
  is_active: boolean;
  start_date: Date | null;
  end_date: Date | null;
  created_at: Date;
}

export interface InsertMenu {
  name: string;
  is_active?: boolean;
  start_date?: Date | null;
  end_date?: Date | null;
}
export type UpdateMenu = Partial<InsertMenu>;

export interface MenuRecipe {
  id: string;
  menu_id: string;
  recipe_id: string;
  cycle_week: 1 | 2 | 3 | 4;
  day_of_week: DayOfWeek;
  meal_category: string;
}

export type InsertMenuRecipe = Omit<MenuRecipe, 'id'>;

// Slot with recipe name denormalised — useful for display
export interface MenuRecipeWithName extends MenuRecipe {
  recipe_name: string;
  recipe_active: boolean;
}

export interface MenuWithRecipes extends Menu {
  recipe: MenuRecipeWithName[];
}

// -------------------------------------------------------------
// PERSON
// -------------------------------------------------------------

export interface Person {
  id: string;
  company_id: string;
  name: string;
  active: boolean;
}

export interface InsertPerson {
  company_id: string;
  name: string;
  active?: boolean;
}
export type UpdatePerson = Partial<InsertPerson>;

export interface PersonWithAllergens extends Person {
  allergen: Allergen[];
}

// -------------------------------------------------------------
// ATTENDANCE
// -------------------------------------------------------------

export interface Attendance {
  id: string;
  person_id: string;
  serving_date: Date | string;
  attending: boolean;
}

export type UpsertAttendance = Omit<Attendance, 'id'>;

// Useful for building headcount views
export interface AttendanceWithPerson extends Attendance {
  person: PersonWithAllergens;
}

// -------------------------------------------------------------
// ORDER
// Wire types are generated from crates/db and crates/api (see
// src/lib/generated). The Rust side stores order_source and status as
// plain strings; the unions are the API's allowed values, narrowed here.
// Dates are Date app-side, as for RECIPE.
// -------------------------------------------------------------

import type { Order as GeneratedOrder } from './generated/Order';
import type { InsertOrder as GeneratedInsertOrder } from './generated/InsertOrder';
import type { UpdateOrder as GeneratedUpdateOrder } from './generated/UpdateOrder';
import type { OrderSummary as GeneratedOrderSummary } from './generated/OrderSummary';
import type { OrderDetail as GeneratedOrderDetail } from './generated/OrderDetail';

export type Order = Narrow<GeneratedOrder, {
  order_source: OrderSource;
  status: OrderStatus;
  serving_date: Date;
  shipment_date: Date;
  created_at: Date;
}>;

export type InsertOrder = Narrow<GeneratedInsertOrder, {
  order_source: OrderSource;
  status?: OrderStatus | null;
  serving_date: Date | string;
  shipment_date: Date | string;
}>;

export type UpdateOrder = Narrow<GeneratedUpdateOrder, {
  status?: OrderStatus | null;
  serving_date?: Date | string | null;
  shipment_date?: Date | string | null;
}>;

// For list views — joins just enough to avoid N+1 lookups
export type OrderSummary = Narrow<GeneratedOrderSummary, {
  order_source: OrderSource;
  status: OrderStatus;
  serving_date: Date;
  shipment_date: Date;
  created_at: Date;
}>;

// For detail view — full relations
export type OrderDetail = Narrow<GeneratedOrderDetail, {
  order_source: OrderSource;
  status: OrderStatus;
  serving_date: Date;
  shipment_date: Date;
  created_at: Date;
  company: Company;
  recipe: Recipe | null;
}>;

// -------------------------------------------------------------
// EXCEL IMPORT
// -------------------------------------------------------------

// Raw shape off the sheet after column mapping, before validation.
// All fields are unknown until Zod parses them.
export interface ExcelRowRaw {
  company: unknown;
  recipe: unknown;
  serving_date: unknown;
  shipment_date: unknown;
  meal_category: unknown;
  amount: unknown;
  portion_size: unknown;
  day: unknown;
  storage: unknown;
  client: unknown;
}

// Validated, parsed row — ready for DB reference lookups.
export interface ExcelRowParsed {
  company: string;
  recipe: string;
  serving_date: string;   // YYYY-MM-DD
  shipment_date: string;  // YYYY-MM-DD
  meal_category: string;
  amount: number;
  portion_size: number | null;
  day: number | null;
  storage: 'f' | 'c' | null;
  client: string | null;
}

// A row that has passed both Zod validation and DB reference checks.
// company/recipe resolved to their UUIDs — ready for INSERT.
export interface ExcelRowResolved {
  company_id: string;
  recipe_id: string;
  serving_date: string;
  shipment_date: string;
  meal_category: string;
  amount: number;
  portion_size: number | null;
  day: number | null;
  frozen: boolean;
  chilled: boolean;
  client: string | null;
}

// Result returned to the caller after an import attempt
export interface ImportResult {
  inserted: number;
  skipped: number;
  errors: ImportRowError[];
  warnings: ImportWarning[];
}

export interface ImportRowError {
  row: number;          // 1-based row index from the sheet
  field: string | null; // null = row-level error (e.g. company not found)
  message: string;
  raw_value?: string | null;
  severity?: 'error' | 'warning';  // default 'error'
  suggestion?: string | null;      // e.g. "Did you mean 'Chicken Breast'?"
}

/**
 * Non-fatal normalization notice surfaced to the user after import.
 *
 * Row-level warnings (`row: number`) attach to a specific sheet row and
 * are grouped by `code` in the UI with row numbers listed. Sheet-level
 * warnings (`row: null`) describe a global condition — e.g. a redundant
 * column was present, extra sheets were ignored — and render as a single
 * line.
 */
export type ImportWarningCode =
  | 'item_column_ignored'
  | 'qty_formula_ignored'
  | 'item_recipe_mismatch'
  | 'storage_both_set'
  | 'storage_missing_defaulted_chilled'
  | 'meal_case_normalized'
  | 'boilerplate_row_stopped'
  | 'extra_sheets_ignored'
  | 'zero_amount_row_skipped';

export interface ImportWarning {
  code: ImportWarningCode;
  row: number | null;   // null = sheet-level
  message: string;
  details?: Record<string, string | number | null>;
}


// -------------------------------------------------------------
// INVITE
// -------------------------------------------------------------

export interface Invite {
  id: string;
  company_id: string;
  email: string;
  token: string;
  expires_at: Date;
  used_at: Date | null;
  created_at: Date;
}

export interface InsertInvite {
  company_id: string;
  email: string;
  token: string;
  expires_at: Date;
}

// -------------------------------------------------------------
// EXCEL IMPORT (continued)
// -------------------------------------------------------------

export interface RecipeExcelRowParsed {
  recipe: string;
  ingredient: string | null;
  amount: number | null;
  unit: string | null;
  allergens: string | null; // comma-separated e.g. "Dairy, Gluten"
}
 
export interface RecipeImportResult {
  recipes_created: number;
  recipes_updated: number;
  ingredients_created: number;
  rows_processed: number;
  errors: ImportRowError[]; // reuse existing type
}
