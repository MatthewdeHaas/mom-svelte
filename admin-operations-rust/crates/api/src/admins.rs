//! `/api/admins/*` — manage which users have the admin role.
//!
//! Admin-only. The role lives on `"user".role` and is the single source of
//! truth (`ADMIN_EMAILS` only changes email copy). Granting access is a role
//! change; the new admin then signs in with a magic link that SvelteKit sends
//! through Better Auth. Revoking is a role change back to `user`.
//!
//! Guards:
//! - You cannot revoke your own admin role (prevents locking yourself out).
//! - You cannot revoke the last remaining admin.
//!
//! The last-admin check is count-then-update, so two concurrent revokes could
//! both pass. That's acceptable for an operations team of a few people; a
//! transactional guard is the fix if that ever matters.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Extension, Json,
};
use db::queries::users::{self, AdminRow};
use domain::{DomainError, Role};
use serde::Deserialize;

use crate::{auth::AuthCtx, error::ApiError, state::AppState};

fn require_admin(auth: &AuthCtx) -> Result<(), ApiError> {
    if auth.role == Role::Admin {
        Ok(())
    } else {
        Err(ApiError::Domain(DomainError::Forbidden))
    }
}

/// Minimal shape check. Deliverability is the email send's problem.
fn normalise_email(raw: &str) -> Result<String, ApiError> {
    let email = raw.trim().to_lowercase();
    let ok = email.len() <= 254
        && email.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty()
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
        });
    if ok {
        Ok(email)
    } else {
        Err(ApiError::Domain(DomainError::Validation(
            "enter a valid email address".into(),
        )))
    }
}

/// `GET /api/admins` — current admins, oldest first.
pub async fn list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthCtx>,
) -> Result<Json<Vec<AdminRow>>, ApiError> {
    require_admin(&auth)?;
    let rows = users::list_admins(&state.pool).await?;
    Ok(Json(rows))
}

#[derive(Debug, Deserialize)]
pub struct GrantBody {
    pub email: String,
}

/// Response for a grant: the admin row plus whether the user row was created.
#[derive(Debug, serde::Serialize)]
pub struct GrantResponse {
    #[serde(flatten)]
    pub admin: AdminRow,
    pub created: bool,
}

/// `POST /api/admins` `{ email }` — make `email` an admin, creating the user
/// row if needed. 201 when the row was created, 200 when promoted in place.
pub async fn grant(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthCtx>,
    Json(body): Json<GrantBody>,
) -> Result<(StatusCode, Json<GrantResponse>), ApiError> {
    require_admin(&auth)?;
    let email = normalise_email(&body.email)?;
    let (admin, created) = users::grant_admin(&state.pool, &email).await?;
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(GrantResponse { admin, created })))
}

/// `DELETE /api/admins/:id` — demote to a regular user.
pub async fn revoke(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthCtx>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    require_admin(&auth)?;
    if id == auth.user_id {
        return Err(ApiError::Domain(DomainError::Validation(
            "you cannot remove your own admin access".into(),
        )));
    }
    if users::count_admins(&state.pool).await? <= 1 {
        return Err(ApiError::Domain(DomainError::Conflict(
            "at least one admin must remain".into(),
        )));
    }
    if users::revoke_admin(&state.pool, &id).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::Domain(DomainError::NotFound))
    }
}
