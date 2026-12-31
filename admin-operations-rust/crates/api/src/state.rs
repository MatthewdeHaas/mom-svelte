//! Shared app state passed through axum's `State` extractor.

use std::sync::Arc;

use sqlx::PgPool;

use crate::auth::NonceCache;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub auth_secret: Arc<Vec<u8>>,
    pub nonce_cache: Arc<NonceCache>,
    /// Lowercased `OWNER_EMAIL`. The only account allowed to grant or
    /// revoke admins. `None` means nobody can manage the team.
    pub owner_email: Option<String>,
}

impl AppState {
    pub fn new(pool: PgPool, auth_secret: Arc<Vec<u8>>) -> Self {
        Self {
            pool,
            auth_secret,
            nonce_cache: Arc::new(NonceCache::new()),
            owner_email: None,
        }
    }

    pub fn with_owner_email(mut self, email: Option<&str>) -> Self {
        self.owner_email = email
            .map(|e| e.trim().to_lowercase())
            .filter(|e| !e.is_empty());
        self
    }
}
