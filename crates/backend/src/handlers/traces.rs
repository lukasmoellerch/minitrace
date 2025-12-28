//! Trace API handlers

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use serde::Deserialize;
use shared::{SearchQuery, Span, SpanStatus, Trace};
use tracing::{info, instrument};

use crate::db;
use crate::state::AppState;

/// Query parameters for trace listing
#[derive(Debug, Deserialize)]
pub struct QueryParams {
    pub q: Option<String>,
}

/// List all traces, optionally filtered by query
#[instrument(name = "list_traces", skip(state, query), fields(otel.kind = "internal"))]
pub async fn list_traces(
    State(state): State<AppState>,
    Query(query): Query<QueryParams>,
) -> Json<Vec<Trace>> {
    // Read from database
    let traces = read_traces_from_store(&state).await;

    // Filter if search query provided
    let filtered = if let Some(ref q) = query.q {
        if q.is_empty() {
            traces
        } else {
            let search = SearchQuery::parse(q);
            filter_traces_with_query(traces, &search)
        }
    } else {
        traces
    };

    // Sort
    let sorted = sort_traces(filtered).await;

    info!(count = sorted.len(), "returning traces");
    Json(sorted)
}

#[instrument(name = "read_store", skip(state), fields(otel.kind = "internal"))]
async fn read_traces_from_store(state: &AppState) -> Vec<Trace> {
    let trace_ids = match db::list_trace_ids(&state.db).await {
        Ok(ids) => ids,
        Err(e) => {
            tracing::error!(error = %e, "failed to list trace IDs from database");
            return Vec::new();
        }
    };

    let mut traces = Vec::with_capacity(trace_ids.len());
    for trace_id in trace_ids {
        match db::get_spans_by_trace_id(&state.db, &trace_id).await {
            Ok(spans) if !spans.is_empty() => {
                traces.push(build_trace(&trace_id, &spans));
            }
            Ok(_) => {}
            Err(e) => {
                tracing::error!(error = %e, trace_id = %trace_id, "failed to get spans for trace");
            }
        }
    }

    traces
}

#[instrument(name = "sort_traces", skip(traces), fields(otel.kind = "internal", count = traces.len()))]
async fn sort_traces(mut traces: Vec<Trace>) -> Vec<Trace> {
    traces.sort_by(|a, b| b.start_time.cmp(&a.start_time));
    traces
}

/// Filter traces using the structured SearchQuery with operators
fn filter_traces_with_query(traces: Vec<Trace>, query: &SearchQuery) -> Vec<Trace> {
    if query.is_empty() {
        return traces;
    }

    traces
        .into_iter()
        .filter(|trace| trace_matches_query(trace, query))
        .collect()
}

/// Check if a trace matches the given search query
fn trace_matches_query(trace: &Trace, query: &SearchQuery) -> bool {
    // Check service filter
    if let Some(ref service) = query.service {
        let service_lower = service.to_lowercase();
        let matches_trace = trace.service_name.to_lowercase().contains(&service_lower);
        let matches_span = trace
            .spans
            .iter()
            .any(|s| s.service_name.to_lowercase().contains(&service_lower));
        if !matches_trace && !matches_span {
            return false;
        }
    }

    // Check trace_id filter
    if let Some(ref trace_id) = query.trace_id {
        if !trace
            .trace_id
            .to_lowercase()
            .contains(&trace_id.to_lowercase())
        {
            return false;
        }
    }

    // Check span_id filter
    if let Some(ref span_id) = query.span_id {
        let span_lower = span_id.to_lowercase();
        if !trace
            .spans
            .iter()
            .any(|s| s.span_id.to_lowercase().contains(&span_lower))
        {
            return false;
        }
    }

    // Check operation/name filter
    if let Some(ref operation) = query.operation {
        let op_lower = operation.to_lowercase();
        let matches_root = trace.root_span_name.to_lowercase().contains(&op_lower);
        let matches_span = trace
            .spans
            .iter()
            .any(|s| s.name.to_lowercase().contains(&op_lower));
        if !matches_root && !matches_span {
            return false;
        }
    }

    // Check status filter
    if let Some(ref status) = query.status {
        let status_lower = status.to_lowercase();
        let has_status = trace.spans.iter().any(|s| match &s.status {
            SpanStatus::Ok => status_lower == "ok",
            SpanStatus::Error => status_lower == "error",
            SpanStatus::Unset => status_lower == "unset",
        });
        if !has_status {
            return false;
        }
    }

    // Check duration_min filter
    if let Some(min_ms) = query.duration_min {
        if trace.duration_ms < min_ms {
            return false;
        }
    }

    // Check duration_max filter
    if let Some(max_ms) = query.duration_max {
        if trace.duration_ms > max_ms {
            return false;
        }
    }

    // Check attribute filters
    for (key, value) in &query.attributes {
        let key_lower = key.to_lowercase();
        let value_lower = value.to_lowercase();
        let has_attr = trace.spans.iter().any(|s| {
            s.attributes.iter().any(|attr| {
                attr.key.to_lowercase().contains(&key_lower)
                    && attr.value.to_lowercase().contains(&value_lower)
            })
        });
        if !has_attr {
            return false;
        }
    }

    // Check free text filter (matches any field)
    if let Some(ref text) = query.text {
        let text_lower = text.to_lowercase();

        // Check trace-level fields
        if trace.service_name.to_lowercase().contains(&text_lower) {
            return true;
        }
        if trace.root_span_name.to_lowercase().contains(&text_lower) {
            return true;
        }
        if trace.trace_id.to_lowercase().contains(&text_lower) {
            return true;
        }

        // Check individual spans
        for span in &trace.spans {
            if span.name.to_lowercase().contains(&text_lower) {
                return true;
            }
            if span.service_name.to_lowercase().contains(&text_lower) {
                return true;
            }
            if span.span_id.to_lowercase().contains(&text_lower) {
                return true;
            }

            // Check span attributes
            for attr in &span.attributes {
                if attr.key.to_lowercase().contains(&text_lower) {
                    return true;
                }
                if attr.value.to_lowercase().contains(&text_lower) {
                    return true;
                }
            }
        }

        return false;
    }

    true
}

/// Get a single trace by ID
#[instrument(name = "get_trace", skip(state), fields(otel.kind = "internal"))]
pub async fn get_trace(
    State(state): State<AppState>,
    Path(trace_id): Path<String>,
) -> Result<Json<Trace>, StatusCode> {
    info!(trace_id = %trace_id, "fetching trace");

    let result = fetch_single_trace(&state, &trace_id).await;

    match result {
        Some(trace) => {
            info!(spans = trace.span_count, "trace found");
            Ok(Json(trace))
        }
        None => {
            info!("trace not found");
            Err(StatusCode::NOT_FOUND)
        }
    }
}

#[instrument(name = "fetch_trace", skip(state), fields(otel.kind = "internal"))]
async fn fetch_single_trace(state: &AppState, trace_id: &str) -> Option<Trace> {
    match db::get_spans_by_trace_id(&state.db, trace_id).await {
        Ok(spans) if !spans.is_empty() => Some(build_trace(trace_id, &spans)),
        Ok(_) => None,
        Err(e) => {
            tracing::error!(error = %e, "failed to fetch trace from database");
            None
        }
    }
}

/// Delete a single trace by ID
#[instrument(name = "delete_trace", skip(state), fields(otel.kind = "internal"))]
pub async fn delete_trace(
    State(state): State<AppState>,
    Path(trace_id): Path<String>,
) -> StatusCode {
    info!(trace_id = %trace_id, "deleting trace");
    
    match db::delete_trace(&state.db, &trace_id).await {
        Ok(true) => {
            info!("trace deleted");
            StatusCode::NO_CONTENT
        }
        Ok(false) => {
            info!("trace not found");
            StatusCode::NOT_FOUND
        }
        Err(e) => {
            tracing::error!(error = %e, "failed to delete trace from database");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}

/// Clear all traces
#[instrument(name = "clear_traces", skip(state), fields(otel.kind = "internal"))]
pub async fn clear_traces(State(state): State<AppState>) -> StatusCode {
    info!("clearing all traces");
    
    match db::clear_traces(&state.db).await {
        Ok(count) => {
            info!(cleared = count, "traces cleared");
            StatusCode::NO_CONTENT
        }
        Err(e) => {
            tracing::error!(error = %e, "failed to clear traces from database");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}

/// Build a Trace object from trace_id and spans
pub fn build_trace(trace_id: &str, spans: &[Span]) -> Trace {
    let start_time = spans
        .iter()
        .map(|s| s.start_time_unix_nano)
        .min()
        .unwrap_or(0);
    let end_time = spans
        .iter()
        .map(|s| s.end_time_unix_nano)
        .max()
        .unwrap_or(0);
    let duration_ms = (end_time - start_time) as f64 / 1_000_000.0;

    // Find root span (no parent)
    let root_span = spans.iter().find(|s| s.parent_span_id.is_none());
    let root_span_name = root_span
        .map(|s| s.name.clone())
        .unwrap_or_else(|| "unknown".to_string());
    let service_name = root_span
        .map(|s| s.service_name.clone())
        .unwrap_or_else(|| "unknown".to_string());

    Trace {
        trace_id: trace_id.to_string(),
        spans: spans.to_vec(),
        start_time,
        end_time,
        root_span_name,
        service_name,
        span_count: spans.len(),
        duration_ms,
    }
}

/// Store spans in the database
pub async fn store_spans(state: &AppState, spans: Vec<Span>) {
    if let Err(e) = db::store_spans(&state.db, spans).await {
        tracing::error!(error = %e, "failed to store spans in database");
    }
}
