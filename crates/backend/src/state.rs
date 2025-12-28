//! Application state definitions

use shared::{LogRecord, Span};
use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
};

/// Type alias for the trace storage
pub type TraceStore = Arc<RwLock<HashMap<String, Vec<Span>>>>;

/// Type alias for the log storage
pub type LogStore = Arc<RwLock<Vec<LogRecord>>>;

/// Application state shared across handlers
#[derive(Clone)]
pub struct AppState {
    pub traces: TraceStore,
    pub logs: LogStore,
}

impl AppState {
    /// Create a new empty application state
    pub fn new() -> Self {
        Self {
            traces: Arc::new(RwLock::new(HashMap::new())),
            logs: Arc::new(RwLock::new(Vec::new())),
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}
