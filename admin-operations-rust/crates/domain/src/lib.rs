//! Pure domain types shared across the Rust workspace.
//!
//! No I/O, no sqlx, no axum — only data definitions. This keeps the
//! downstream crates independent of DB and HTTP machinery.

use serde::{Deserialize, Serialize};

// Excel-import wire types. Kept in the pure-types crate so the `excel`
// (business logic) and `api` (HTTP) crates can both name them without a
// shared heavy dependency.
pub mod import;
pub use import::{ImportPreview, ImportResult, ImportRowError, ImportWarning};

// Recipe-import wire types. Pure data; split from `excel::recipes` so
// `db::queries::recipe_imports` can name `RecipeExcelRowParsed` without
// requiring `db → excel` (that edge already runs the other way for the
// orders path and reversing it would introduce a cycle).
pub mod recipes;
pub use recipes::{
    FuzzyMatch, ParseRecipesResult, RecipeExcelRowParsed, RecipeImportPreview, RecipeImportResult,
};

// ---------------------------------------------------------------
// Roles
// ---------------------------------------------------------------

/// Mirrors the `role` column on `"user"` (migration 002).
///
/// SvelteKit sends this as a plain lowercase string in the
/// `X-Internal-Role` header. Any unrecognised value is treated as
/// `Client` — the least-privileged role — defensively.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Admin,
    Client,
}

impl Role {
    /// Case-insensitive parse. Unknown or empty → `Client`.
    pub fn from_header(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "admin" => Role::Admin,
            // "client" or anything else — default to least privilege.
            _ => Role::Client,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::Client => "client",
        }
    }
}

// ---------------------------------------------------------------
// Errors
// ---------------------------------------------------------------

/// Top-level error type used by handlers. HTTP crates convert this
/// into an `IntoResponse`; business-logic crates return it directly.
#[derive(Debug, thiserror::Error)]
pub enum DomainError {
    #[error("not found")]
    NotFound,

    #[error("forbidden")]
    Forbidden,

    #[error("validation: {0}")]
    Validation(String),

    #[error("conflict: {0}")]
    Conflict(String),

    #[error("internal: {0}")]
    Internal(String),
}
