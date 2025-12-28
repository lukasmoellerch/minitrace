//! HTTP request handlers

pub mod logs;
pub mod otlp;
pub mod traces;

// Re-export commonly used handlers
pub use logs::{clear_logs, delete_log, get_log, list_logs, store_logs};
pub use otlp::{receive_otlp_logs, receive_otlp_traces};
pub use traces::{clear_traces, delete_trace, get_trace, list_traces, store_spans};
