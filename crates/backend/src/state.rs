//! Application state definitions

use crate::db::DbPool;

/// Application state shared across handlers
#[derive(Clone)]
pub struct AppState {
    pub db: DbPool,
}

impl AppState {
    /// Create a new application state with the given database pool
    pub fn new(db: DbPool) -> Self {
        Self { db }
    }
}
