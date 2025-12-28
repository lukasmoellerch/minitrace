//! Log API handlers

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use serde::Deserialize;
use shared::{LogRecord, LogSeverity, SearchQuery};
use tracing::{info, instrument};

use crate::db;
use crate::state::AppState;

/// Query parameters for log listing
#[derive(Debug, Deserialize)]
pub struct QueryParams {
    pub q: Option<String>,
}

/// List all logs, optionally filtered by query
#[instrument(name = "list_logs", skip(state, query), fields(otel.kind = "internal"))]
pub async fn list_logs(
    State(state): State<AppState>,
    Query(query): Query<QueryParams>,
) -> Json<Vec<LogRecord>> {
    // Read from database
    let logs = read_logs_from_store(&state).await;

    // Filter if search query provided
    let filtered = if let Some(ref q) = query.q {
        if q.is_empty() {
            logs
        } else {
            let search = SearchQuery::parse(q);
            filter_logs_with_query(logs, &search)
        }
    } else {
        logs
    };

    // Sort by timestamp descending
    let sorted = sort_logs(filtered);

    info!(count = sorted.len(), "returning logs");
    Json(sorted)
}

async fn read_logs_from_store(state: &AppState) -> Vec<LogRecord> {
    match db::list_logs(&state.db).await {
        Ok(logs) => logs,
        Err(e) => {
            tracing::error!(error = %e, "failed to list logs from database");
            Vec::new()
        }
    }
}

fn sort_logs(mut logs: Vec<LogRecord>) -> Vec<LogRecord> {
    logs.sort_by(|a, b| b.timestamp_unix_nano.cmp(&a.timestamp_unix_nano));
    logs
}

/// Filter logs using the structured SearchQuery with operators
fn filter_logs_with_query(logs: Vec<LogRecord>, query: &SearchQuery) -> Vec<LogRecord> {
    if query.is_empty() {
        return logs;
    }

    logs.into_iter()
        .filter(|log| log_matches_query(log, query))
        .collect()
}

/// Check if a log record matches the given search query
fn log_matches_query(log: &LogRecord, query: &SearchQuery) -> bool {
    // Check service filter
    if let Some(ref service) = query.service {
        if !log
            .service_name
            .to_lowercase()
            .contains(&service.to_lowercase())
        {
            return false;
        }
    }

    // Check trace_id filter
    if let Some(ref trace_id) = query.trace_id {
        match &log.trace_id {
            Some(log_trace_id) => {
                if !log_trace_id
                    .to_lowercase()
                    .contains(&trace_id.to_lowercase())
                {
                    return false;
                }
            }
            None => return false,
        }
    }

    // Check span_id filter
    if let Some(ref span_id) = query.span_id {
        match &log.span_id {
            Some(log_span_id) => {
                if !log_span_id
                    .to_lowercase()
                    .contains(&span_id.to_lowercase())
                {
                    return false;
                }
            }
            None => return false,
        }
    }

    // Check level/severity filter
    if let Some(ref level) = query.level {
        let level_lower = level.to_lowercase();
        let log_level = log.severity.as_str().to_lowercase();
        let log_text = log.severity_text.to_lowercase();

        // Match by level name
        let matches = log_level.contains(&level_lower) || log_text.contains(&level_lower);

        // Also support >= comparisons like "error" matching error and fatal
        let severity_matches = match level_lower.as_str() {
            "trace" => matches!(
                log.severity,
                LogSeverity::Trace
                    | LogSeverity::Trace2
                    | LogSeverity::Trace3
                    | LogSeverity::Trace4
            ),
            "debug" => matches!(
                log.severity,
                LogSeverity::Debug
                    | LogSeverity::Debug2
                    | LogSeverity::Debug3
                    | LogSeverity::Debug4
            ),
            "info" => matches!(
                log.severity,
                LogSeverity::Info | LogSeverity::Info2 | LogSeverity::Info3 | LogSeverity::Info4
            ),
            "warn" | "warning" => matches!(
                log.severity,
                LogSeverity::Warn | LogSeverity::Warn2 | LogSeverity::Warn3 | LogSeverity::Warn4
            ),
            "error" => matches!(
                log.severity,
                LogSeverity::Error
                    | LogSeverity::Error2
                    | LogSeverity::Error3
                    | LogSeverity::Error4
            ),
            "fatal" => matches!(
                log.severity,
                LogSeverity::Fatal
                    | LogSeverity::Fatal2
                    | LogSeverity::Fatal3
                    | LogSeverity::Fatal4
            ),
            _ => matches,
        };

        if !severity_matches {
            return false;
        }
    }

    // Check attribute filters
    for (key, value) in &query.attributes {
        let key_lower = key.to_lowercase();
        let value_lower = value.to_lowercase();
        let has_attr = log.attributes.iter().any(|attr| {
            attr.key.to_lowercase().contains(&key_lower)
                && attr.value.to_lowercase().contains(&value_lower)
        }) || log.resource_attributes.iter().any(|attr| {
            attr.key.to_lowercase().contains(&key_lower)
                && attr.value.to_lowercase().contains(&value_lower)
        });
        if !has_attr {
            return false;
        }
    }

    // Check free text filter (matches any field)
    if let Some(ref text) = query.text {
        let text_lower = text.to_lowercase();

        // Check log fields
        if log.body.to_lowercase().contains(&text_lower) {
            return true;
        }
        if log.service_name.to_lowercase().contains(&text_lower) {
            return true;
        }
        if log.severity_text.to_lowercase().contains(&text_lower) {
            return true;
        }
        if log.severity.as_str().to_lowercase().contains(&text_lower) {
            return true;
        }
        if let Some(ref trace_id) = log.trace_id {
            if trace_id.to_lowercase().contains(&text_lower) {
                return true;
            }
        }
        if let Some(ref span_id) = log.span_id {
            if span_id.to_lowercase().contains(&text_lower) {
                return true;
            }
        }

        // Check attributes
        for attr in &log.attributes {
            if attr.key.to_lowercase().contains(&text_lower) {
                return true;
            }
            if attr.value.to_lowercase().contains(&text_lower) {
                return true;
            }
        }
        for attr in &log.resource_attributes {
            if attr.key.to_lowercase().contains(&text_lower) {
                return true;
            }
            if attr.value.to_lowercase().contains(&text_lower) {
                return true;
            }
        }

        return false;
    }

    true
}

/// Get a single log by ID
#[instrument(name = "get_log", skip(state), fields(otel.kind = "internal"))]
pub async fn get_log(
    State(state): State<AppState>,
    Path(log_id): Path<String>,
) -> Result<Json<LogRecord>, StatusCode> {
    info!(log_id = %log_id, "fetching log");

    match db::get_log_by_id(&state.db, &log_id).await {
        Ok(Some(log)) => {
            info!("log found");
            Ok(Json(log))
        }
        Ok(None) => {
            info!("log not found");
            Err(StatusCode::NOT_FOUND)
        }
        Err(e) => {
            tracing::error!(error = %e, "failed to fetch log from database");
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

/// Delete a single log by ID
#[instrument(name = "delete_log", skip(state), fields(otel.kind = "internal"))]
pub async fn delete_log(State(state): State<AppState>, Path(log_id): Path<String>) -> StatusCode {
    info!(log_id = %log_id, "deleting log");
    
    match db::delete_log(&state.db, &log_id).await {
        Ok(true) => {
            info!("log deleted");
            StatusCode::NO_CONTENT
        }
        Ok(false) => {
            info!("log not found");
            StatusCode::NOT_FOUND
        }
        Err(e) => {
            tracing::error!(error = %e, "failed to delete log from database");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}

/// Clear all logs
#[instrument(name = "clear_logs", skip(state), fields(otel.kind = "internal"))]
pub async fn clear_logs(State(state): State<AppState>) -> StatusCode {
    info!("clearing all logs");
    
    match db::clear_logs(&state.db).await {
        Ok(count) => {
            info!(cleared = count, "logs cleared");
            StatusCode::NO_CONTENT
        }
        Err(e) => {
            tracing::error!(error = %e, "failed to clear logs from database");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}

/// Store logs in the database
pub async fn store_logs(state: &AppState, logs: Vec<LogRecord>) {
    if let Err(e) = db::store_logs(&state.db, logs).await {
        tracing::error!(error = %e, "failed to store logs in database");
    }
}
