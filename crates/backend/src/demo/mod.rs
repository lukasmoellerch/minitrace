//! Demo data generation for traces and logs

pub mod logs;
pub mod traces;

use rand::Rng;

// Re-export the handlers
pub use logs::generate_demo_logs;
pub use traces::generate_demo_traces;

/// Generate a random trace ID (32 hex characters)
pub fn generate_trace_id() -> String {
    let mut rng = rand::rng();
    format!("{:032x}", rng.random::<u128>())
}

/// Generate a random span ID (16 hex characters)
pub fn generate_span_id() -> String {
    let mut rng = rand::rng();
    format!("{:016x}", rng.random::<u64>())
}

/// Get current time in nanoseconds with some random offset
pub fn now_nanos() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let mut rng = rand::rng();
    // Add some randomness to spread traces over time (last 5 minutes)
    let offset: u64 = rng.random_range(0..300_000_000_000);
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64
        - offset
}

/// Convert milliseconds to nanoseconds
pub fn ms_to_nanos(ms: u64) -> u64 {
    ms * 1_000_000
}

/// Generate a random log ID (16 hex characters)
pub fn generate_log_id() -> String {
    let mut rng = rand::rng();
    format!("{:016x}", rng.random::<u64>())
}
