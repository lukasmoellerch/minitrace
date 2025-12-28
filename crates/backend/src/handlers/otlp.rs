//! OTLP (OpenTelemetry Protocol) receiver handlers

use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
};

use crate::state::AppState;
use crate::{otlp, otlp_logs};

use super::logs::store_logs;
use super::traces::store_spans;

/// Receive OTLP traces (both protobuf and JSON formats)
///
/// Note: We don't instrument this handler to avoid infinite recursion
/// (it would generate traces that get sent back to itself)
pub async fn receive_otlp_traces(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> StatusCode {
    let content_type = headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    let result = if content_type.contains("application/json") {
        otlp::parse_otlp_json(&body)
    } else {
        otlp::parse_otlp_proto(&body)
    };

    match result {
        Ok(spans) => {
            if !spans.is_empty() {
                store_spans(&state, spans).await;
            }
            StatusCode::OK
        }
        Err(_) => StatusCode::BAD_REQUEST,
    }
}

/// Receive OTLP logs (both protobuf and JSON formats)
///
/// Note: We don't instrument this handler to avoid infinite recursion
pub async fn receive_otlp_logs(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> StatusCode {
    let content_type = headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    let result = if content_type.contains("application/json") {
        otlp_logs::parse_otlp_logs_json(&body)
    } else {
        otlp_logs::parse_otlp_logs_proto(&body)
    };

    match result {
        Ok(logs) => {
            if !logs.is_empty() {
                store_logs(&state, logs).await;
            }
            StatusCode::OK
        }
        Err(_) => StatusCode::BAD_REQUEST,
    }
}
