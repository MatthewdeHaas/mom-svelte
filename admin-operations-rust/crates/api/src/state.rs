//! Shared app state passed through axum's `State` extractor.

use std::sync::Arc;

use sqlx::PgPool;

use crate::auth::NonceCache;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub auth_secret: Arc<Vec<u8>>,
    pub nonce_cache: Arc<NonceCache>,
}

impl AppState {
    pub fn new(pool: PgPool, auth_secret: Arc<Vec<u8>>) -> Self {
        Self {
            pool,
            auth_secret,
            nonce_cache: Arc::new(NonceCache::new()),
        }
    }
}
