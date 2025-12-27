use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, Request, StatusCode},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use opentelemetry::trace::TracerProvider;
use opentelemetry_otlp::WithExportConfig;
use opentelemetry_sdk::{trace::TracerProvider as SdkTracerProvider, Resource};
use shared::{Span, Trace};
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, RwLock},
    time::Duration,
};
use tower_http::{
    classify::ServerErrorsFailureClass,
    cors::{Any, CorsLayer},
    trace::{DefaultOnRequest, DefaultOnResponse, TraceLayer},
};
use tracing::{info, info_span, instrument, Level, Span as TracingSpan};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod otlp;

type TraceStore = Arc<RwLock<HashMap<String, Vec<Span>>>>;

#[derive(Clone)]
pub struct AppState {
    pub traces: TraceStore,
}

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
}

fn init_tracing() {
    // Create OTLP HTTP exporter that sends to ourselves
    let exporter = opentelemetry_otlp::SpanExporter::builder()
        .with_http()
        .with_endpoint("http://127.0.0.1:3000/v1/traces")
        .with_timeout(Duration::from_secs(3))
        .build()
        .expect("Failed to create OTLP exporter");

    // Build the tracer provider
    let provider = SdkTracerProvider::builder()
        .with_batch_exporter(exporter, opentelemetry_sdk::runtime::Tokio)
        .with_resource(Resource::new(vec![opentelemetry::KeyValue::new(
            "service.name",
            "minitrace",
        )]))
        .build();

    let tracer = provider.tracer("minitrace");

    // Create the OpenTelemetry layer
    let otel_layer = tracing_opentelemetry::layer().with_tracer(tracer);

    // Initialize tracing subscriber
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .with_target(true)
                .with_level(true),
        )
        .with(tracing_subscriber::EnvFilter::new("info,tower_http=debug"))
        .with(otel_layer)
        .init();
}

#[tokio::main]
async fn main() {
    let traces: TraceStore = Arc::new(RwLock::new(HashMap::new()));

    let state = AppState { traces };

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    // Create a detailed trace layer that captures HTTP request info
    let trace_layer = TraceLayer::new_for_http()
        .make_span_with(|request: &Request<_>| {
            let method = request.method().as_str();
            let uri = request.uri().path();
            let version = format!("{:?}", request.version());
            
            info_span!(
                "http_request",
                http.method = %method,
                http.target = %uri,
                http.flavor = %version,
                http.status_code = tracing::field::Empty,
                http.user_agent = request
                    .headers()
                    .get("user-agent")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or(""),
                otel.name = %format!("{} {}", method, uri),
                otel.kind = "server",
            )
        })
        .on_request(DefaultOnRequest::new().level(Level::INFO))
        .on_response(
            DefaultOnResponse::new()
                .level(Level::INFO)
                .include_headers(true)
        )
        .on_failure(|error: ServerErrorsFailureClass, _latency: Duration, _span: &TracingSpan| {
            tracing::error!(error = %error, "request failed");
        });

    let app = Router::new()
        // Trace API (for frontend)
        .route("/api/traces", get(list_traces))
        .route("/api/traces/{trace_id}", get(get_trace).delete(delete_trace))
        .route("/api/traces", axum::routing::delete(clear_traces))
        // OTLP receiver endpoint
        .route("/v1/traces", post(receive_otlp_traces))
        .layer(trace_layer)
        .layer(cors)
        .with_state(state);

    let addr = SocketAddr::from(([127, 0, 0, 1], 3000));

    println!("Minitrace - OpenTelemetry Trace Viewer");
    println!();
    println!("Server:        http://{}", addr);
    println!("OTLP endpoint: http://{}/v1/traces", addr);
    println!("Trace API:     http://{}/api/traces", addr);
    println!();
    println!("Configure your application to send traces to the OTLP endpoint.");
    println!();

    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();

    // Initialize tracing after server is bound
    tokio::spawn(async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        init_tracing();
        info!("Tracing initialized - minitrace traces will be sent to self");
    });

    axum::serve(listener, app).await.unwrap();
}

// ============ Trace API Handlers ============

#[instrument(name = "list_traces", skip(state, query), fields(otel.kind = "internal"))]
async fn list_traces(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> Json<Vec<Trace>> {
    // Read from store
    let traces = read_traces_from_store(&state).await;
    
    // Filter if search query provided
    let filtered = if let Some(ref q) = query.q {
        if q.is_empty() {
            traces
        } else {
            filter_traces(traces, q).await
        }
    } else {
        traces
    };
    
    // Sort
    let sorted = sort_traces(filtered).await;
    
    info!(count = sorted.len(), query = ?query.q, "returning traces");
    Json(sorted)
}

#[instrument(name = "read_store", skip(state), fields(otel.kind = "internal"))]
async fn read_traces_from_store(state: &AppState) -> Vec<Trace> {
    let store = state.traces.read().unwrap();
    store
        .iter()
        .map(|(trace_id, spans)| build_trace(trace_id, spans))
        .collect()
}

#[instrument(name = "sort_traces", skip(traces), fields(otel.kind = "internal", count = traces.len()))]
async fn sort_traces(mut traces: Vec<Trace>) -> Vec<Trace> {
    traces.sort_by(|a, b| b.start_time.cmp(&a.start_time));
    traces
}

#[instrument(name = "filter_traces", skip(traces), fields(otel.kind = "internal", query = %query))]
async fn filter_traces(traces: Vec<Trace>, query: &str) -> Vec<Trace> {
    let query_lower = query.to_lowercase();
    
    traces
        .into_iter()
        .filter(|trace| {
            // Check trace-level fields
            if trace.service_name.to_lowercase().contains(&query_lower) {
                return true;
            }
            if trace.root_span_name.to_lowercase().contains(&query_lower) {
                return true;
            }
            if trace.trace_id.to_lowercase().contains(&query_lower) {
                return true;
            }
            
            // Check individual spans
            for span in &trace.spans {
                if span.name.to_lowercase().contains(&query_lower) {
                    return true;
                }
                if span.service_name.to_lowercase().contains(&query_lower) {
                    return true;
                }
                if span.span_id.to_lowercase().contains(&query_lower) {
                    return true;
                }
                
                // Check span attributes
                for attr in &span.attributes {
                    if attr.key.to_lowercase().contains(&query_lower) {
                        return true;
                    }
                    if attr.value.to_lowercase().contains(&query_lower) {
                        return true;
                    }
                }
            }
            
            false
        })
        .collect()
}

#[instrument(name = "get_trace", skip(state), fields(otel.kind = "internal"))]
async fn get_trace(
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
    let store = state.traces.read().unwrap();
    store.get(trace_id).map(|spans| build_trace(trace_id, spans))
}

#[instrument(name = "delete_trace", skip(state), fields(otel.kind = "internal"))]
async fn delete_trace(State(state): State<AppState>, Path(trace_id): Path<String>) -> StatusCode {
    info!(trace_id = %trace_id, "deleting trace");
    let mut store = state.traces.write().unwrap();
    if store.remove(&trace_id).is_some() {
        info!("trace deleted");
        StatusCode::NO_CONTENT
    } else {
        info!("trace not found");
        StatusCode::NOT_FOUND
    }
}

#[instrument(name = "clear_traces", skip(state), fields(otel.kind = "internal"))]
async fn clear_traces(State(state): State<AppState>) -> StatusCode {
    info!("clearing all traces");
    let mut store = state.traces.write().unwrap();
    let count = store.len();
    store.clear();
    info!(cleared = count, "traces cleared");
    StatusCode::NO_CONTENT
}

fn build_trace(trace_id: &str, spans: &[Span]) -> Trace {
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

// ============ OTLP Receiver ============

// Note: We don't instrument receive_otlp_traces to avoid infinite recursion
// (it would generate traces that get sent back to itself)
async fn receive_otlp_traces(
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
                store_spans(&state, spans);
            }
            StatusCode::OK
        }
        Err(_) => StatusCode::BAD_REQUEST,
    }
}

fn store_spans(state: &AppState, spans: Vec<Span>) {
    let mut store = state.traces.write().unwrap();
    for span in spans {
        store
            .entry(span.trace_id.clone())
            .or_insert_with(Vec::new)
            .push(span);
    }
}
