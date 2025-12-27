use axum::{
    body::Body,
    body::Bytes,
    extract::{Path, Query, State},
    http::{header, HeaderMap, Request, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use opentelemetry::trace::TracerProvider;
use opentelemetry_otlp::WithExportConfig;
use opentelemetry_sdk::{trace::TracerProvider as SdkTracerProvider, Resource};
use rand::Rng;
use rust_embed::Embed;
use serde::Deserialize;
use shared::{Span, SpanAttribute, SpanStatus, Trace};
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

#[derive(Embed)]
#[folder = "../frontend/dist"]
#[allow(dead_code)]
struct Assets;

type TraceStore = Arc<RwLock<HashMap<String, Vec<Span>>>>;

#[derive(Clone)]
pub struct AppState {
    pub traces: TraceStore,
}

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
}

async fn serve_static(uri: Uri) -> impl IntoResponse {
    let path = uri.path().trim_start_matches('/');

    // Try the exact path first, then fall back to index.html for SPA routing
    let path = if path.is_empty() { "index.html" } else { path };

    match Assets::get(path) {
        Some(content) => {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            Response::builder()
                .header(header::CONTENT_TYPE, mime.as_ref())
                .body(Body::from(content.data.to_vec()))
                .unwrap()
        }
        None => {
            // For SPA routing: return index.html for unknown paths
            match Assets::get("index.html") {
                Some(content) => Response::builder()
                    .header(header::CONTENT_TYPE, "text/html")
                    .body(Body::from(content.data.to_vec()))
                    .unwrap(),
                None => Response::builder()
                    .status(StatusCode::NOT_FOUND)
                    .body(Body::from(
                        "Frontend not found. Build with: cd crates/frontend && trunk build",
                    ))
                    .unwrap(),
            }
        }
    }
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
                .include_headers(true),
        )
        .on_failure(
            |error: ServerErrorsFailureClass, _latency: Duration, _span: &TracingSpan| {
                tracing::error!(error = %error, "request failed");
            },
        );

    let app = Router::new()
        // Trace API (for frontend)
        .route("/api/traces", get(list_traces))
        .route(
            "/api/traces/{trace_id}",
            get(get_trace).delete(delete_trace),
        )
        .route("/api/traces", axum::routing::delete(clear_traces))
        // Demo traces endpoint
        .route("/api/demo-traces", post(generate_demo_traces))
        // OTLP receiver endpoint
        .route("/v1/traces", post(receive_otlp_traces))
        .layer(trace_layer)
        .layer(cors)
        .with_state(state)
        // Serve embedded frontend for all other routes
        .fallback(serve_static);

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

    info!(count = sorted.len(), "returning traces");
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

#[instrument(name = "filter_traces", skip_all, fields(otel.kind = "internal"))]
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
    store
        .get(trace_id)
        .map(|spans| build_trace(trace_id, spans))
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

// ============ Demo Trace Generation ============

#[derive(Debug, Deserialize)]
pub struct DemoTracesQuery {
    pub count: Option<usize>,
}

async fn generate_demo_traces(
    State(state): State<AppState>,
    Query(query): Query<DemoTracesQuery>,
) -> StatusCode {
    let count = query.count.unwrap_or(5);
    info!(count = count, "generating demo traces");

    let mut all_spans = Vec::new();

    for i in 0..count {
        let trace_type = i % 11;
        let spans = match trace_type {
            0 => generate_api_gateway_trace(),
            1 => generate_database_trace(),
            2 => generate_microservices_trace(),
            3 => generate_error_trace(),
            4 => generate_async_job_trace(),
            5 => generate_cache_trace(),
            6 => generate_complex_trace(),
            7 => generate_data_pipeline_trace(),
            8 => generate_distributed_saga_trace(),
            9 => generate_ml_inference_trace(),
            _ => generate_mega_distributed_trace(),
        };
        all_spans.extend(spans);
    }

    store_spans(&state, all_spans);
    StatusCode::CREATED
}

fn generate_trace_id() -> String {
    let mut rng = rand::rng();
    format!("{:032x}", rng.random::<u128>())
}

fn generate_span_id() -> String {
    let mut rng = rand::rng();
    format!("{:016x}", rng.random::<u64>())
}

fn now_nanos() -> u64 {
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

fn ms_to_nanos(ms: u64) -> u64 {
    ms * 1_000_000
}

/// API Gateway trace: gateway -> auth -> backend -> response
fn generate_api_gateway_trace() -> Vec<Span> {
    let trace_id = generate_trace_id();
    let start = now_nanos();

    let gateway_span_id = generate_span_id();
    let auth_span_id = generate_span_id();
    let backend_span_id = generate_span_id();
    let serialize_span_id = generate_span_id();

    vec![
        Span {
            trace_id: trace_id.clone(),
            span_id: gateway_span_id.clone(),
            parent_span_id: None,
            name: "POST /api/users".to_string(),
            service_name: "api-gateway".to_string(),
            start_time_unix_nano: start,
            end_time_unix_nano: start + ms_to_nanos(145),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "http.method".to_string(),
                    value: "POST".to_string(),
                },
                SpanAttribute {
                    key: "http.url".to_string(),
                    value: "/api/users".to_string(),
                },
                SpanAttribute {
                    key: "http.status_code".to_string(),
                    value: "201".to_string(),
                },
                SpanAttribute {
                    key: "http.user_agent".to_string(),
                    value: "Mozilla/5.0".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: auth_span_id.clone(),
            parent_span_id: Some(gateway_span_id.clone()),
            name: "authenticate".to_string(),
            service_name: "auth-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(5),
            end_time_unix_nano: start + ms_to_nanos(25),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "auth.method".to_string(),
                    value: "JWT".to_string(),
                },
                SpanAttribute {
                    key: "auth.user_id".to_string(),
                    value: "usr_12345".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: backend_span_id.clone(),
            parent_span_id: Some(gateway_span_id.clone()),
            name: "create_user".to_string(),
            service_name: "user-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(30),
            end_time_unix_nano: start + ms_to_nanos(120),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "user.email".to_string(),
                    value: "new@example.com".to_string(),
                },
                SpanAttribute {
                    key: "db.operation".to_string(),
                    value: "INSERT".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: serialize_span_id,
            parent_span_id: Some(gateway_span_id),
            name: "serialize_response".to_string(),
            service_name: "api-gateway".to_string(),
            start_time_unix_nano: start + ms_to_nanos(125),
            end_time_unix_nano: start + ms_to_nanos(140),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "response.size_bytes".to_string(),
                value: "1024".to_string(),
            }],
        },
    ]
}

/// Database-heavy trace: service -> multiple DB queries
fn generate_database_trace() -> Vec<Span> {
    let trace_id = generate_trace_id();
    let start = now_nanos();

    let root_span_id = generate_span_id();
    let query1_id = generate_span_id();
    let query2_id = generate_span_id();
    let query3_id = generate_span_id();
    let commit_id = generate_span_id();

    vec![
        Span {
            trace_id: trace_id.clone(),
            span_id: root_span_id.clone(),
            parent_span_id: None,
            name: "GET /reports/monthly".to_string(),
            service_name: "reporting-service".to_string(),
            start_time_unix_nano: start,
            end_time_unix_nano: start + ms_to_nanos(350),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "http.method".to_string(),
                    value: "GET".to_string(),
                },
                SpanAttribute {
                    key: "report.type".to_string(),
                    value: "monthly".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: query1_id,
            parent_span_id: Some(root_span_id.clone()),
            name: "SELECT orders".to_string(),
            service_name: "postgres".to_string(),
            start_time_unix_nano: start + ms_to_nanos(10),
            end_time_unix_nano: start + ms_to_nanos(95),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "db.system".to_string(),
                    value: "postgresql".to_string(),
                },
                SpanAttribute {
                    key: "db.statement".to_string(),
                    value: "SELECT * FROM orders WHERE created_at > $1".to_string(),
                },
                SpanAttribute {
                    key: "db.rows_affected".to_string(),
                    value: "1542".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: query2_id,
            parent_span_id: Some(root_span_id.clone()),
            name: "SELECT customers".to_string(),
            service_name: "postgres".to_string(),
            start_time_unix_nano: start + ms_to_nanos(100),
            end_time_unix_nano: start + ms_to_nanos(180),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "db.system".to_string(),
                    value: "postgresql".to_string(),
                },
                SpanAttribute {
                    key: "db.statement".to_string(),
                    value: "SELECT id, name FROM customers WHERE id = ANY($1)".to_string(),
                },
                SpanAttribute {
                    key: "db.rows_affected".to_string(),
                    value: "328".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: query3_id,
            parent_span_id: Some(root_span_id.clone()),
            name: "aggregate_metrics".to_string(),
            service_name: "clickhouse".to_string(),
            start_time_unix_nano: start + ms_to_nanos(185),
            end_time_unix_nano: start + ms_to_nanos(290),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "db.system".to_string(),
                    value: "clickhouse".to_string(),
                },
                SpanAttribute {
                    key: "db.statement".to_string(),
                    value: "SELECT sum(amount), count(*) FROM metrics GROUP BY day".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: commit_id,
            parent_span_id: Some(root_span_id),
            name: "cache_result".to_string(),
            service_name: "redis".to_string(),
            start_time_unix_nano: start + ms_to_nanos(295),
            end_time_unix_nano: start + ms_to_nanos(310),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "db.system".to_string(),
                    value: "redis".to_string(),
                },
                SpanAttribute {
                    key: "db.operation".to_string(),
                    value: "SETEX".to_string(),
                },
                SpanAttribute {
                    key: "cache.ttl_seconds".to_string(),
                    value: "3600".to_string(),
                },
            ],
        },
    ]
}

/// Microservices chain: frontend -> api -> order -> inventory -> payment
fn generate_microservices_trace() -> Vec<Span> {
    let trace_id = generate_trace_id();
    let start = now_nanos();

    let frontend_id = generate_span_id();
    let api_id = generate_span_id();
    let order_id = generate_span_id();
    let inventory_id = generate_span_id();
    let payment_id = generate_span_id();
    let notification_id = generate_span_id();

    vec![
        Span {
            trace_id: trace_id.clone(),
            span_id: frontend_id.clone(),
            parent_span_id: None,
            name: "checkout_flow".to_string(),
            service_name: "web-frontend".to_string(),
            start_time_unix_nano: start,
            end_time_unix_nano: start + ms_to_nanos(520),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "user.id".to_string(),
                    value: "usr_98765".to_string(),
                },
                SpanAttribute {
                    key: "cart.items_count".to_string(),
                    value: "3".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: api_id.clone(),
            parent_span_id: Some(frontend_id),
            name: "POST /checkout".to_string(),
            service_name: "api-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(15),
            end_time_unix_nano: start + ms_to_nanos(490),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "http.method".to_string(),
                    value: "POST".to_string(),
                },
                SpanAttribute {
                    key: "http.status_code".to_string(),
                    value: "200".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: order_id.clone(),
            parent_span_id: Some(api_id.clone()),
            name: "create_order".to_string(),
            service_name: "order-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(25),
            end_time_unix_nano: start + ms_to_nanos(180),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "order.id".to_string(),
                    value: "ord_abc123".to_string(),
                },
                SpanAttribute {
                    key: "order.total".to_string(),
                    value: "$149.99".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: inventory_id,
            parent_span_id: Some(order_id),
            name: "reserve_inventory".to_string(),
            service_name: "inventory-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(50),
            end_time_unix_nano: start + ms_to_nanos(120),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "inventory.items".to_string(),
                    value: "3".to_string(),
                },
                SpanAttribute {
                    key: "inventory.warehouse".to_string(),
                    value: "us-west-2".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: payment_id,
            parent_span_id: Some(api_id.clone()),
            name: "process_payment".to_string(),
            service_name: "payment-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(200),
            end_time_unix_nano: start + ms_to_nanos(380),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "payment.provider".to_string(),
                    value: "stripe".to_string(),
                },
                SpanAttribute {
                    key: "payment.amount".to_string(),
                    value: "14999".to_string(),
                },
                SpanAttribute {
                    key: "payment.currency".to_string(),
                    value: "USD".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: notification_id,
            parent_span_id: Some(api_id),
            name: "send_confirmation".to_string(),
            service_name: "notification-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(400),
            end_time_unix_nano: start + ms_to_nanos(470),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "notification.type".to_string(),
                    value: "email".to_string(),
                },
                SpanAttribute {
                    key: "notification.template".to_string(),
                    value: "order_confirmation".to_string(),
                },
            ],
        },
    ]
}

/// Error trace: request that fails partway through
fn generate_error_trace() -> Vec<Span> {
    let trace_id = generate_trace_id();
    let start = now_nanos();

    let root_id = generate_span_id();
    let validate_id = generate_span_id();
    let process_id = generate_span_id();
    let db_id = generate_span_id();

    vec![
        Span {
            trace_id: trace_id.clone(),
            span_id: root_id.clone(),
            parent_span_id: None,
            name: "PUT /api/products/{id}".to_string(),
            service_name: "product-service".to_string(),
            start_time_unix_nano: start,
            end_time_unix_nano: start + ms_to_nanos(85),
            status: SpanStatus::Error,
            attributes: vec![
                SpanAttribute {
                    key: "http.method".to_string(),
                    value: "PUT".to_string(),
                },
                SpanAttribute {
                    key: "http.status_code".to_string(),
                    value: "500".to_string(),
                },
                SpanAttribute {
                    key: "error".to_string(),
                    value: "true".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: validate_id,
            parent_span_id: Some(root_id.clone()),
            name: "validate_input".to_string(),
            service_name: "product-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(5),
            end_time_unix_nano: start + ms_to_nanos(15),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "validation.passed".to_string(),
                value: "true".to_string(),
            }],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: process_id.clone(),
            parent_span_id: Some(root_id),
            name: "update_product".to_string(),
            service_name: "product-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(20),
            end_time_unix_nano: start + ms_to_nanos(80),
            status: SpanStatus::Error,
            attributes: vec![
                SpanAttribute {
                    key: "error".to_string(),
                    value: "true".to_string(),
                },
                SpanAttribute {
                    key: "exception.type".to_string(),
                    value: "DatabaseException".to_string(),
                },
                SpanAttribute {
                    key: "exception.message".to_string(),
                    value: "Connection timeout after 50ms".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: db_id,
            parent_span_id: Some(process_id),
            name: "UPDATE products".to_string(),
            service_name: "postgres".to_string(),
            start_time_unix_nano: start + ms_to_nanos(25),
            end_time_unix_nano: start + ms_to_nanos(75),
            status: SpanStatus::Error,
            attributes: vec![
                SpanAttribute {
                    key: "db.system".to_string(),
                    value: "postgresql".to_string(),
                },
                SpanAttribute {
                    key: "db.statement".to_string(),
                    value: "UPDATE products SET name = $1 WHERE id = $2".to_string(),
                },
                SpanAttribute {
                    key: "error".to_string(),
                    value: "true".to_string(),
                },
                SpanAttribute {
                    key: "exception.message".to_string(),
                    value: "FATAL: too many connections for role \"app_user\"".to_string(),
                },
            ],
        },
    ]
}

/// Async job trace: background worker processing
fn generate_async_job_trace() -> Vec<Span> {
    let trace_id = generate_trace_id();
    let start = now_nanos();

    let job_id = generate_span_id();
    let fetch_id = generate_span_id();
    let process_id = generate_span_id();
    let upload_id = generate_span_id();
    let cleanup_id = generate_span_id();

    vec![
        Span {
            trace_id: trace_id.clone(),
            span_id: job_id.clone(),
            parent_span_id: None,
            name: "process_video_job".to_string(),
            service_name: "video-worker".to_string(),
            start_time_unix_nano: start,
            end_time_unix_nano: start + ms_to_nanos(2500),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "job.id".to_string(),
                    value: "job_xyz789".to_string(),
                },
                SpanAttribute {
                    key: "job.type".to_string(),
                    value: "video_transcode".to_string(),
                },
                SpanAttribute {
                    key: "job.priority".to_string(),
                    value: "high".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: fetch_id,
            parent_span_id: Some(job_id.clone()),
            name: "fetch_source".to_string(),
            service_name: "s3".to_string(),
            start_time_unix_nano: start + ms_to_nanos(50),
            end_time_unix_nano: start + ms_to_nanos(450),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "s3.bucket".to_string(),
                    value: "uploads-raw".to_string(),
                },
                SpanAttribute {
                    key: "s3.key".to_string(),
                    value: "videos/input.mp4".to_string(),
                },
                SpanAttribute {
                    key: "s3.bytes".to_string(),
                    value: "52428800".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: process_id,
            parent_span_id: Some(job_id.clone()),
            name: "transcode_video".to_string(),
            service_name: "video-worker".to_string(),
            start_time_unix_nano: start + ms_to_nanos(500),
            end_time_unix_nano: start + ms_to_nanos(1800),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "video.input_format".to_string(),
                    value: "mp4".to_string(),
                },
                SpanAttribute {
                    key: "video.output_format".to_string(),
                    value: "webm".to_string(),
                },
                SpanAttribute {
                    key: "video.resolution".to_string(),
                    value: "1920x1080".to_string(),
                },
                SpanAttribute {
                    key: "video.duration_seconds".to_string(),
                    value: "127".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: upload_id,
            parent_span_id: Some(job_id.clone()),
            name: "upload_result".to_string(),
            service_name: "s3".to_string(),
            start_time_unix_nano: start + ms_to_nanos(1850),
            end_time_unix_nano: start + ms_to_nanos(2300),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "s3.bucket".to_string(),
                    value: "uploads-processed".to_string(),
                },
                SpanAttribute {
                    key: "s3.key".to_string(),
                    value: "videos/output.webm".to_string(),
                },
                SpanAttribute {
                    key: "s3.bytes".to_string(),
                    value: "41943040".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: cleanup_id,
            parent_span_id: Some(job_id),
            name: "cleanup_temp".to_string(),
            service_name: "video-worker".to_string(),
            start_time_unix_nano: start + ms_to_nanos(2350),
            end_time_unix_nano: start + ms_to_nanos(2450),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "cleanup.files_deleted".to_string(),
                value: "3".to_string(),
            }],
        },
    ]
}

/// Cache trace: cache hit/miss patterns
fn generate_cache_trace() -> Vec<Span> {
    let trace_id = generate_trace_id();
    let start = now_nanos();

    let root_id = generate_span_id();
    let cache_check_id = generate_span_id();
    let db_id = generate_span_id();
    let cache_set_id = generate_span_id();

    let mut rng = rand::rng();
    let cache_hit = rng.random_bool(0.3);

    let mut spans = vec![
        Span {
            trace_id: trace_id.clone(),
            span_id: root_id.clone(),
            parent_span_id: None,
            name: "GET /api/products/{id}".to_string(),
            service_name: "product-api".to_string(),
            start_time_unix_nano: start,
            end_time_unix_nano: start + ms_to_nanos(if cache_hit { 25 } else { 120 }),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "http.method".to_string(),
                    value: "GET".to_string(),
                },
                SpanAttribute {
                    key: "http.status_code".to_string(),
                    value: "200".to_string(),
                },
                SpanAttribute {
                    key: "cache.hit".to_string(),
                    value: cache_hit.to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: cache_check_id.clone(),
            parent_span_id: Some(root_id.clone()),
            name: "cache_get".to_string(),
            service_name: "redis".to_string(),
            start_time_unix_nano: start + ms_to_nanos(3),
            end_time_unix_nano: start + ms_to_nanos(8),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "db.system".to_string(),
                    value: "redis".to_string(),
                },
                SpanAttribute {
                    key: "db.operation".to_string(),
                    value: "GET".to_string(),
                },
                SpanAttribute {
                    key: "cache.key".to_string(),
                    value: "product:12345".to_string(),
                },
                SpanAttribute {
                    key: "cache.hit".to_string(),
                    value: cache_hit.to_string(),
                },
            ],
        },
    ];

    if !cache_hit {
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: db_id,
            parent_span_id: Some(root_id.clone()),
            name: "SELECT product".to_string(),
            service_name: "postgres".to_string(),
            start_time_unix_nano: start + ms_to_nanos(15),
            end_time_unix_nano: start + ms_to_nanos(85),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "db.system".to_string(),
                    value: "postgresql".to_string(),
                },
                SpanAttribute {
                    key: "db.statement".to_string(),
                    value: "SELECT * FROM products WHERE id = $1".to_string(),
                },
            ],
        });
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: cache_set_id,
            parent_span_id: Some(root_id),
            name: "cache_set".to_string(),
            service_name: "redis".to_string(),
            start_time_unix_nano: start + ms_to_nanos(90),
            end_time_unix_nano: start + ms_to_nanos(110),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "db.system".to_string(),
                    value: "redis".to_string(),
                },
                SpanAttribute {
                    key: "db.operation".to_string(),
                    value: "SETEX".to_string(),
                },
                SpanAttribute {
                    key: "cache.key".to_string(),
                    value: "product:12345".to_string(),
                },
                SpanAttribute {
                    key: "cache.ttl_seconds".to_string(),
                    value: "300".to_string(),
                },
            ],
        });
    }

    spans
}

/// Complex trace with many nested spans
fn generate_complex_trace() -> Vec<Span> {
    let trace_id = generate_trace_id();
    let start = now_nanos();

    let root_id = generate_span_id();
    let middleware_id = generate_span_id();
    let auth_id = generate_span_id();
    let rate_limit_id = generate_span_id();
    let handler_id = generate_span_id();
    let validate_id = generate_span_id();
    let enrich_id = generate_span_id();
    let db_read_id = generate_span_id();
    let external_api_id = generate_span_id();
    let transform_id = generate_span_id();
    let db_write_id = generate_span_id();
    let audit_id = generate_span_id();
    let response_id = generate_span_id();

    vec![
        Span {
            trace_id: trace_id.clone(),
            span_id: root_id.clone(),
            parent_span_id: None,
            name: "POST /api/orders/bulk".to_string(),
            service_name: "order-gateway".to_string(),
            start_time_unix_nano: start,
            end_time_unix_nano: start + ms_to_nanos(750),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "http.method".to_string(),
                    value: "POST".to_string(),
                },
                SpanAttribute {
                    key: "http.status_code".to_string(),
                    value: "201".to_string(),
                },
                SpanAttribute {
                    key: "orders.count".to_string(),
                    value: "15".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: middleware_id.clone(),
            parent_span_id: Some(root_id.clone()),
            name: "middleware_chain".to_string(),
            service_name: "order-gateway".to_string(),
            start_time_unix_nano: start + ms_to_nanos(2),
            end_time_unix_nano: start + ms_to_nanos(45),
            status: SpanStatus::Ok,
            attributes: vec![],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: auth_id,
            parent_span_id: Some(middleware_id.clone()),
            name: "jwt_verify".to_string(),
            service_name: "auth-middleware".to_string(),
            start_time_unix_nano: start + ms_to_nanos(5),
            end_time_unix_nano: start + ms_to_nanos(20),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "auth.claims.sub".to_string(),
                    value: "user_123".to_string(),
                },
                SpanAttribute {
                    key: "auth.claims.role".to_string(),
                    value: "admin".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: rate_limit_id,
            parent_span_id: Some(middleware_id),
            name: "rate_limit_check".to_string(),
            service_name: "rate-limiter".to_string(),
            start_time_unix_nano: start + ms_to_nanos(22),
            end_time_unix_nano: start + ms_to_nanos(40),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "rate_limit.bucket".to_string(),
                    value: "api_write".to_string(),
                },
                SpanAttribute {
                    key: "rate_limit.remaining".to_string(),
                    value: "47".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: handler_id.clone(),
            parent_span_id: Some(root_id.clone()),
            name: "bulk_order_handler".to_string(),
            service_name: "order-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(50),
            end_time_unix_nano: start + ms_to_nanos(700),
            status: SpanStatus::Ok,
            attributes: vec![],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: validate_id,
            parent_span_id: Some(handler_id.clone()),
            name: "validate_orders".to_string(),
            service_name: "order-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(55),
            end_time_unix_nano: start + ms_to_nanos(100),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "validation.rules_checked".to_string(),
                value: "12".to_string(),
            }],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: enrich_id.clone(),
            parent_span_id: Some(handler_id.clone()),
            name: "enrich_data".to_string(),
            service_name: "order-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(105),
            end_time_unix_nano: start + ms_to_nanos(320),
            status: SpanStatus::Ok,
            attributes: vec![],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: db_read_id,
            parent_span_id: Some(enrich_id.clone()),
            name: "batch_select_products".to_string(),
            service_name: "postgres".to_string(),
            start_time_unix_nano: start + ms_to_nanos(110),
            end_time_unix_nano: start + ms_to_nanos(200),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "db.system".to_string(),
                    value: "postgresql".to_string(),
                },
                SpanAttribute {
                    key: "db.statement".to_string(),
                    value: "SELECT * FROM products WHERE id = ANY($1)".to_string(),
                },
                SpanAttribute {
                    key: "db.rows_affected".to_string(),
                    value: "15".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: external_api_id,
            parent_span_id: Some(enrich_id),
            name: "fetch_pricing".to_string(),
            service_name: "pricing-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(210),
            end_time_unix_nano: start + ms_to_nanos(310),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "pricing.tier".to_string(),
                    value: "enterprise".to_string(),
                },
                SpanAttribute {
                    key: "pricing.discount_applied".to_string(),
                    value: "15%".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: transform_id,
            parent_span_id: Some(handler_id.clone()),
            name: "transform_orders".to_string(),
            service_name: "order-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(325),
            end_time_unix_nano: start + ms_to_nanos(400),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "transform.output_format".to_string(),
                value: "internal_v2".to_string(),
            }],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: db_write_id,
            parent_span_id: Some(handler_id.clone()),
            name: "batch_insert_orders".to_string(),
            service_name: "postgres".to_string(),
            start_time_unix_nano: start + ms_to_nanos(410),
            end_time_unix_nano: start + ms_to_nanos(580),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "db.system".to_string(),
                    value: "postgresql".to_string(),
                },
                SpanAttribute {
                    key: "db.statement".to_string(),
                    value: "INSERT INTO orders (...) VALUES ...".to_string(),
                },
                SpanAttribute {
                    key: "db.rows_affected".to_string(),
                    value: "15".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: audit_id,
            parent_span_id: Some(handler_id),
            name: "write_audit_log".to_string(),
            service_name: "audit-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(590),
            end_time_unix_nano: start + ms_to_nanos(650),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "audit.action".to_string(),
                    value: "bulk_order_create".to_string(),
                },
                SpanAttribute {
                    key: "audit.actor".to_string(),
                    value: "user_123".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: response_id,
            parent_span_id: Some(root_id),
            name: "serialize_response".to_string(),
            service_name: "order-gateway".to_string(),
            start_time_unix_nano: start + ms_to_nanos(710),
            end_time_unix_nano: start + ms_to_nanos(740),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "response.size_bytes".to_string(),
                    value: "4096".to_string(),
                },
                SpanAttribute {
                    key: "response.format".to_string(),
                    value: "json".to_string(),
                },
            ],
        },
    ]
}

/// Data pipeline trace: ETL with parallel processing, fan-out/fan-in
fn generate_data_pipeline_trace() -> Vec<Span> {
    let trace_id = generate_trace_id();
    let start = now_nanos();

    let pipeline_id = generate_span_id();
    let extract_id = generate_span_id();
    let s3_read1_id = generate_span_id();
    let s3_read2_id = generate_span_id();
    let s3_read3_id = generate_span_id();
    let kafka_read_id = generate_span_id();
    let transform_id = generate_span_id();
    let parse1_id = generate_span_id();
    let parse2_id = generate_span_id();
    let parse3_id = generate_span_id();
    let validate_id = generate_span_id();
    let enrich_id = generate_span_id();
    let geo_lookup_id = generate_span_id();
    let user_lookup_id = generate_span_id();
    let aggregate_id = generate_span_id();
    let load_id = generate_span_id();
    let warehouse_id = generate_span_id();
    let cache_update_id = generate_span_id();
    let notify_id = generate_span_id();

    vec![
        Span {
            trace_id: trace_id.clone(),
            span_id: pipeline_id.clone(),
            parent_span_id: None,
            name: "daily_analytics_pipeline".to_string(),
            service_name: "data-orchestrator".to_string(),
            start_time_unix_nano: start,
            end_time_unix_nano: start + ms_to_nanos(4500),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "pipeline.id".to_string(),
                    value: "pipe_daily_2024".to_string(),
                },
                SpanAttribute {
                    key: "pipeline.records_processed".to_string(),
                    value: "2847593".to_string(),
                },
                SpanAttribute {
                    key: "pipeline.partitions".to_string(),
                    value: "128".to_string(),
                },
            ],
        },
        // Extract phase
        Span {
            trace_id: trace_id.clone(),
            span_id: extract_id.clone(),
            parent_span_id: Some(pipeline_id.clone()),
            name: "extract_phase".to_string(),
            service_name: "data-orchestrator".to_string(),
            start_time_unix_nano: start + ms_to_nanos(10),
            end_time_unix_nano: start + ms_to_nanos(1200),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "phase".to_string(),
                    value: "extract".to_string(),
                },
                SpanAttribute {
                    key: "sources".to_string(),
                    value: "4".to_string(),
                },
            ],
        },
        // Parallel S3 reads
        Span {
            trace_id: trace_id.clone(),
            span_id: s3_read1_id,
            parent_span_id: Some(extract_id.clone()),
            name: "read_events_partition_0-42".to_string(),
            service_name: "s3-reader".to_string(),
            start_time_unix_nano: start + ms_to_nanos(20),
            end_time_unix_nano: start + ms_to_nanos(850),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "s3.bucket".to_string(),
                    value: "raw-events".to_string(),
                },
                SpanAttribute {
                    key: "s3.prefix".to_string(),
                    value: "dt=2024-01-15/".to_string(),
                },
                SpanAttribute {
                    key: "s3.files_read".to_string(),
                    value: "43".to_string(),
                },
                SpanAttribute {
                    key: "s3.bytes_read".to_string(),
                    value: "1073741824".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: s3_read2_id,
            parent_span_id: Some(extract_id.clone()),
            name: "read_events_partition_43-85".to_string(),
            service_name: "s3-reader".to_string(),
            start_time_unix_nano: start + ms_to_nanos(20),
            end_time_unix_nano: start + ms_to_nanos(920),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "s3.bucket".to_string(),
                    value: "raw-events".to_string(),
                },
                SpanAttribute {
                    key: "s3.files_read".to_string(),
                    value: "43".to_string(),
                },
                SpanAttribute {
                    key: "s3.bytes_read".to_string(),
                    value: "987654321".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: s3_read3_id,
            parent_span_id: Some(extract_id.clone()),
            name: "read_events_partition_86-128".to_string(),
            service_name: "s3-reader".to_string(),
            start_time_unix_nano: start + ms_to_nanos(20),
            end_time_unix_nano: start + ms_to_nanos(780),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "s3.bucket".to_string(),
                    value: "raw-events".to_string(),
                },
                SpanAttribute {
                    key: "s3.files_read".to_string(),
                    value: "42".to_string(),
                },
                SpanAttribute {
                    key: "s3.bytes_read".to_string(),
                    value: "856432100".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: kafka_read_id,
            parent_span_id: Some(extract_id.clone()),
            name: "read_kafka_backfill".to_string(),
            service_name: "kafka-consumer".to_string(),
            start_time_unix_nano: start + ms_to_nanos(50),
            end_time_unix_nano: start + ms_to_nanos(1100),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "kafka.topic".to_string(),
                    value: "events-replay".to_string(),
                },
                SpanAttribute {
                    key: "kafka.consumer_group".to_string(),
                    value: "pipeline-backfill".to_string(),
                },
                SpanAttribute {
                    key: "kafka.messages".to_string(),
                    value: "524288".to_string(),
                },
            ],
        },
        // Transform phase
        Span {
            trace_id: trace_id.clone(),
            span_id: transform_id.clone(),
            parent_span_id: Some(pipeline_id.clone()),
            name: "transform_phase".to_string(),
            service_name: "spark-cluster".to_string(),
            start_time_unix_nano: start + ms_to_nanos(1250),
            end_time_unix_nano: start + ms_to_nanos(3200),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "spark.app_id".to_string(),
                    value: "app-20240115-001".to_string(),
                },
                SpanAttribute {
                    key: "spark.executors".to_string(),
                    value: "32".to_string(),
                },
            ],
        },
        // Parallel parsing
        Span {
            trace_id: trace_id.clone(),
            span_id: parse1_id,
            parent_span_id: Some(transform_id.clone()),
            name: "parse_json_events".to_string(),
            service_name: "spark-executor-1".to_string(),
            start_time_unix_nano: start + ms_to_nanos(1260),
            end_time_unix_nano: start + ms_to_nanos(1900),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "records.input".to_string(),
                    value: "1200000".to_string(),
                },
                SpanAttribute {
                    key: "records.valid".to_string(),
                    value: "1198542".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: parse2_id,
            parent_span_id: Some(transform_id.clone()),
            name: "parse_avro_events".to_string(),
            service_name: "spark-executor-2".to_string(),
            start_time_unix_nano: start + ms_to_nanos(1260),
            end_time_unix_nano: start + ms_to_nanos(1750),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "records.input".to_string(),
                    value: "900000".to_string(),
                },
                SpanAttribute {
                    key: "schema.version".to_string(),
                    value: "v3.2.1".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: parse3_id,
            parent_span_id: Some(transform_id.clone()),
            name: "parse_protobuf_events".to_string(),
            service_name: "spark-executor-3".to_string(),
            start_time_unix_nano: start + ms_to_nanos(1260),
            end_time_unix_nano: start + ms_to_nanos(1680),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "records.input".to_string(),
                value: "747593".to_string(),
            }],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: validate_id,
            parent_span_id: Some(transform_id.clone()),
            name: "validate_schema".to_string(),
            service_name: "schema-registry".to_string(),
            start_time_unix_nano: start + ms_to_nanos(1950),
            end_time_unix_nano: start + ms_to_nanos(2100),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "schema.checks".to_string(),
                    value: "47".to_string(),
                },
                SpanAttribute {
                    key: "schema.failures".to_string(),
                    value: "0".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: enrich_id.clone(),
            parent_span_id: Some(transform_id.clone()),
            name: "enrich_records".to_string(),
            service_name: "enrichment-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(2150),
            end_time_unix_nano: start + ms_to_nanos(2900),
            status: SpanStatus::Ok,
            attributes: vec![],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: geo_lookup_id,
            parent_span_id: Some(enrich_id.clone()),
            name: "geo_ip_lookup".to_string(),
            service_name: "maxmind-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(2160),
            end_time_unix_nano: start + ms_to_nanos(2600),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "lookups".to_string(),
                    value: "2847593".to_string(),
                },
                SpanAttribute {
                    key: "cache_hit_rate".to_string(),
                    value: "94.2%".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: user_lookup_id,
            parent_span_id: Some(enrich_id.clone()),
            name: "user_profile_join".to_string(),
            service_name: "user-data-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(2160),
            end_time_unix_nano: start + ms_to_nanos(2850),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "users.matched".to_string(),
                    value: "2134567".to_string(),
                },
                SpanAttribute {
                    key: "users.anonymous".to_string(),
                    value: "713026".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: aggregate_id,
            parent_span_id: Some(transform_id),
            name: "aggregate_metrics".to_string(),
            service_name: "spark-cluster".to_string(),
            start_time_unix_nano: start + ms_to_nanos(2920),
            end_time_unix_nano: start + ms_to_nanos(3150),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "aggregations".to_string(),
                value: "daily,hourly,by_country,by_device".to_string(),
            }],
        },
        // Load phase
        Span {
            trace_id: trace_id.clone(),
            span_id: load_id.clone(),
            parent_span_id: Some(pipeline_id.clone()),
            name: "load_phase".to_string(),
            service_name: "data-orchestrator".to_string(),
            start_time_unix_nano: start + ms_to_nanos(3250),
            end_time_unix_nano: start + ms_to_nanos(4400),
            status: SpanStatus::Ok,
            attributes: vec![],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: warehouse_id,
            parent_span_id: Some(load_id.clone()),
            name: "write_to_warehouse".to_string(),
            service_name: "snowflake".to_string(),
            start_time_unix_nano: start + ms_to_nanos(3260),
            end_time_unix_nano: start + ms_to_nanos(4100),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "snowflake.warehouse".to_string(),
                    value: "ANALYTICS_WH".to_string(),
                },
                SpanAttribute {
                    key: "snowflake.table".to_string(),
                    value: "EVENTS_FACT".to_string(),
                },
                SpanAttribute {
                    key: "rows_inserted".to_string(),
                    value: "2847593".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: cache_update_id,
            parent_span_id: Some(load_id.clone()),
            name: "update_dashboard_cache".to_string(),
            service_name: "redis-cluster".to_string(),
            start_time_unix_nano: start + ms_to_nanos(4120),
            end_time_unix_nano: start + ms_to_nanos(4300),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "cache.keys_updated".to_string(),
                value: "256".to_string(),
            }],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: notify_id,
            parent_span_id: Some(pipeline_id),
            name: "send_completion_notification".to_string(),
            service_name: "notification-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(4420),
            end_time_unix_nano: start + ms_to_nanos(4480),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "notification.channel".to_string(),
                    value: "slack".to_string(),
                },
                SpanAttribute {
                    key: "notification.recipients".to_string(),
                    value: "#data-team".to_string(),
                },
            ],
        },
    ]
}

/// Distributed saga trace: Multi-service transaction with compensations
fn generate_distributed_saga_trace() -> Vec<Span> {
    let trace_id = generate_trace_id();
    let start = now_nanos();
    let mut rng = rand::rng();
    let has_failure = rng.random_bool(0.3);

    let saga_id = generate_span_id();
    let reserve_inventory_id = generate_span_id();
    let inv_db_id = generate_span_id();
    let reserve_payment_id = generate_span_id();
    let payment_auth_id = generate_span_id();
    let fraud_check_id = generate_span_id();
    let create_shipment_id = generate_span_id();
    let carrier_api_id = generate_span_id();
    let update_order_id = generate_span_id();
    let send_email_id = generate_span_id();
    // Compensation spans (only if failure)
    let comp_payment_id = generate_span_id();
    let comp_inventory_id = generate_span_id();

    let mut spans = vec![
        Span {
            trace_id: trace_id.clone(),
            span_id: saga_id.clone(),
            parent_span_id: None,
            name: "order_fulfillment_saga".to_string(),
            service_name: "saga-orchestrator".to_string(),
            start_time_unix_nano: start,
            end_time_unix_nano: start + ms_to_nanos(if has_failure { 1800 } else { 1200 }),
            status: if has_failure {
                SpanStatus::Error
            } else {
                SpanStatus::Ok
            },
            attributes: vec![
                SpanAttribute {
                    key: "saga.id".to_string(),
                    value: "saga_ord_98765".to_string(),
                },
                SpanAttribute {
                    key: "saga.type".to_string(),
                    value: "order_fulfillment".to_string(),
                },
                SpanAttribute {
                    key: "saga.outcome".to_string(),
                    value: if has_failure {
                        "compensated"
                    } else {
                        "completed"
                    }
                    .to_string(),
                },
            ],
        },
        // Step 1: Reserve inventory
        Span {
            trace_id: trace_id.clone(),
            span_id: reserve_inventory_id.clone(),
            parent_span_id: Some(saga_id.clone()),
            name: "step_1_reserve_inventory".to_string(),
            service_name: "inventory-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(10),
            end_time_unix_nano: start + ms_to_nanos(180),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "saga.step".to_string(),
                    value: "1".to_string(),
                },
                SpanAttribute {
                    key: "inventory.sku".to_string(),
                    value: "SKU-12345".to_string(),
                },
                SpanAttribute {
                    key: "inventory.quantity".to_string(),
                    value: "2".to_string(),
                },
                SpanAttribute {
                    key: "inventory.reservation_id".to_string(),
                    value: "res_abc123".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: inv_db_id,
            parent_span_id: Some(reserve_inventory_id.clone()),
            name: "UPDATE inventory SET reserved".to_string(),
            service_name: "postgres".to_string(),
            start_time_unix_nano: start + ms_to_nanos(50),
            end_time_unix_nano: start + ms_to_nanos(150),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "db.system".to_string(),
                    value: "postgresql".to_string(),
                },
                SpanAttribute {
                    key: "db.operation".to_string(),
                    value: "UPDATE".to_string(),
                },
            ],
        },
        // Step 2: Reserve payment
        Span {
            trace_id: trace_id.clone(),
            span_id: reserve_payment_id.clone(),
            parent_span_id: Some(saga_id.clone()),
            name: "step_2_reserve_payment".to_string(),
            service_name: "payment-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(200),
            end_time_unix_nano: start + ms_to_nanos(550),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "saga.step".to_string(),
                    value: "2".to_string(),
                },
                SpanAttribute {
                    key: "payment.amount".to_string(),
                    value: "299.99".to_string(),
                },
                SpanAttribute {
                    key: "payment.currency".to_string(),
                    value: "USD".to_string(),
                },
                SpanAttribute {
                    key: "payment.hold_id".to_string(),
                    value: "hold_xyz789".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: payment_auth_id,
            parent_span_id: Some(reserve_payment_id.clone()),
            name: "authorize_card".to_string(),
            service_name: "stripe-client".to_string(),
            start_time_unix_nano: start + ms_to_nanos(220),
            end_time_unix_nano: start + ms_to_nanos(420),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "stripe.intent_id".to_string(),
                value: "pi_1234567890".to_string(),
            }],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: fraud_check_id,
            parent_span_id: Some(reserve_payment_id),
            name: "fraud_risk_assessment".to_string(),
            service_name: "fraud-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(430),
            end_time_unix_nano: start + ms_to_nanos(530),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "fraud.score".to_string(),
                    value: "12".to_string(),
                },
                SpanAttribute {
                    key: "fraud.threshold".to_string(),
                    value: "75".to_string(),
                },
                SpanAttribute {
                    key: "fraud.decision".to_string(),
                    value: "approve".to_string(),
                },
            ],
        },
        // Step 3: Create shipment
        Span {
            trace_id: trace_id.clone(),
            span_id: create_shipment_id.clone(),
            parent_span_id: Some(saga_id.clone()),
            name: "step_3_create_shipment".to_string(),
            service_name: "shipping-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(570),
            end_time_unix_nano: start + ms_to_nanos(if has_failure { 850 } else { 900 }),
            status: if has_failure {
                SpanStatus::Error
            } else {
                SpanStatus::Ok
            },
            attributes: vec![
                SpanAttribute {
                    key: "saga.step".to_string(),
                    value: "3".to_string(),
                },
                SpanAttribute {
                    key: "shipping.carrier".to_string(),
                    value: "fedex".to_string(),
                },
                SpanAttribute {
                    key: "shipping.service".to_string(),
                    value: "ground".to_string(),
                },
                SpanAttribute {
                    key: if has_failure {
                        "error"
                    } else {
                        "shipping.tracking"
                    }
                    .to_string(),
                    value: if has_failure {
                        "Carrier API timeout"
                    } else {
                        "794644790138"
                    }
                    .to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: carrier_api_id,
            parent_span_id: Some(create_shipment_id),
            name: "fedex_create_shipment_api".to_string(),
            service_name: "fedex-client".to_string(),
            start_time_unix_nano: start + ms_to_nanos(590),
            end_time_unix_nano: start + ms_to_nanos(if has_failure { 840 } else { 850 }),
            status: if has_failure {
                SpanStatus::Error
            } else {
                SpanStatus::Ok
            },
            attributes: vec![
                SpanAttribute {
                    key: "http.method".to_string(),
                    value: "POST".to_string(),
                },
                SpanAttribute {
                    key: "http.url".to_string(),
                    value: "https://api.fedex.com/ship/v1/shipments".to_string(),
                },
                SpanAttribute {
                    key: "http.status_code".to_string(),
                    value: if has_failure { "504" } else { "201" }.to_string(),
                },
            ],
        },
    ];

    if has_failure {
        // Add compensation spans
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: comp_payment_id,
            parent_span_id: Some(saga_id.clone()),
            name: "compensate_release_payment_hold".to_string(),
            service_name: "payment-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(900),
            end_time_unix_nano: start + ms_to_nanos(1200),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "saga.compensation".to_string(),
                    value: "true".to_string(),
                },
                SpanAttribute {
                    key: "saga.compensating_step".to_string(),
                    value: "2".to_string(),
                },
                SpanAttribute {
                    key: "payment.hold_id".to_string(),
                    value: "hold_xyz789".to_string(),
                },
            ],
        });
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: comp_inventory_id,
            parent_span_id: Some(saga_id),
            name: "compensate_release_inventory".to_string(),
            service_name: "inventory-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(1220),
            end_time_unix_nano: start + ms_to_nanos(1500),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "saga.compensation".to_string(),
                    value: "true".to_string(),
                },
                SpanAttribute {
                    key: "saga.compensating_step".to_string(),
                    value: "1".to_string(),
                },
                SpanAttribute {
                    key: "inventory.reservation_id".to_string(),
                    value: "res_abc123".to_string(),
                },
            ],
        });
    } else {
        // Add success path spans
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: update_order_id,
            parent_span_id: Some(saga_id.clone()),
            name: "step_4_finalize_order".to_string(),
            service_name: "order-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(920),
            end_time_unix_nano: start + ms_to_nanos(1050),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "saga.step".to_string(),
                    value: "4".to_string(),
                },
                SpanAttribute {
                    key: "order.status".to_string(),
                    value: "confirmed".to_string(),
                },
            ],
        });
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: send_email_id,
            parent_span_id: Some(saga_id),
            name: "step_5_send_confirmation".to_string(),
            service_name: "email-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(1070),
            end_time_unix_nano: start + ms_to_nanos(1180),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "saga.step".to_string(),
                    value: "5".to_string(),
                },
                SpanAttribute {
                    key: "email.template".to_string(),
                    value: "order_confirmed_v2".to_string(),
                },
            ],
        });
    }

    spans
}

/// ML inference trace: Model serving with preprocessing and multiple models
fn generate_ml_inference_trace() -> Vec<Span> {
    let trace_id = generate_trace_id();
    let start = now_nanos();

    let request_id = generate_span_id();
    let preprocess_id = generate_span_id();
    let download_id = generate_span_id();
    let resize_id = generate_span_id();
    let normalize_id = generate_span_id();
    let embed_id = generate_span_id();
    let inference_id = generate_span_id();
    let classifier_id = generate_span_id();
    let detector_id = generate_span_id();
    let segmentation_id = generate_span_id();
    let ensemble_id = generate_span_id();
    let postprocess_id = generate_span_id();
    let nms_id = generate_span_id();
    let format_id = generate_span_id();
    let cache_id = generate_span_id();
    let log_id = generate_span_id();

    vec![
        Span {
            trace_id: trace_id.clone(),
            span_id: request_id.clone(),
            parent_span_id: None,
            name: "POST /v1/vision/analyze".to_string(),
            service_name: "ml-gateway".to_string(),
            start_time_unix_nano: start,
            end_time_unix_nano: start + ms_to_nanos(890),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "http.method".to_string(),
                    value: "POST".to_string(),
                },
                SpanAttribute {
                    key: "http.status_code".to_string(),
                    value: "200".to_string(),
                },
                SpanAttribute {
                    key: "ml.request_id".to_string(),
                    value: "req_vision_abc123".to_string(),
                },
                SpanAttribute {
                    key: "ml.model_version".to_string(),
                    value: "v2.3.1".to_string(),
                },
            ],
        },
        // Preprocessing
        Span {
            trace_id: trace_id.clone(),
            span_id: preprocess_id.clone(),
            parent_span_id: Some(request_id.clone()),
            name: "preprocess_image".to_string(),
            service_name: "preprocessing-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(5),
            end_time_unix_nano: start + ms_to_nanos(180),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "image.original_size".to_string(),
                value: "4032x3024".to_string(),
            }],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: download_id,
            parent_span_id: Some(preprocess_id.clone()),
            name: "download_from_s3".to_string(),
            service_name: "s3".to_string(),
            start_time_unix_nano: start + ms_to_nanos(10),
            end_time_unix_nano: start + ms_to_nanos(65),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "s3.bucket".to_string(),
                    value: "user-uploads".to_string(),
                },
                SpanAttribute {
                    key: "s3.key".to_string(),
                    value: "images/raw/img_12345.jpg".to_string(),
                },
                SpanAttribute {
                    key: "s3.size_bytes".to_string(),
                    value: "3145728".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: resize_id,
            parent_span_id: Some(preprocess_id.clone()),
            name: "resize_image".to_string(),
            service_name: "preprocessing-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(70),
            end_time_unix_nano: start + ms_to_nanos(120),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "image.target_size".to_string(),
                    value: "640x640".to_string(),
                },
                SpanAttribute {
                    key: "image.interpolation".to_string(),
                    value: "bilinear".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: normalize_id,
            parent_span_id: Some(preprocess_id.clone()),
            name: "normalize_tensor".to_string(),
            service_name: "preprocessing-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(125),
            end_time_unix_nano: start + ms_to_nanos(145),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "normalization".to_string(),
                value: "imagenet".to_string(),
            }],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: embed_id,
            parent_span_id: Some(preprocess_id),
            name: "generate_embeddings".to_string(),
            service_name: "clip-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(150),
            end_time_unix_nano: start + ms_to_nanos(175),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "embedding.model".to_string(),
                    value: "clip-vit-base".to_string(),
                },
                SpanAttribute {
                    key: "embedding.dim".to_string(),
                    value: "512".to_string(),
                },
            ],
        },
        // Model inference
        Span {
            trace_id: trace_id.clone(),
            span_id: inference_id.clone(),
            parent_span_id: Some(request_id.clone()),
            name: "model_inference".to_string(),
            service_name: "triton-inference-server".to_string(),
            start_time_unix_nano: start + ms_to_nanos(190),
            end_time_unix_nano: start + ms_to_nanos(680),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "triton.model_repository".to_string(),
                    value: "/models".to_string(),
                },
                SpanAttribute {
                    key: "triton.gpu".to_string(),
                    value: "nvidia-a100-40gb".to_string(),
                },
            ],
        },
        // Parallel model execution
        Span {
            trace_id: trace_id.clone(),
            span_id: classifier_id,
            parent_span_id: Some(inference_id.clone()),
            name: "image_classifier_resnet152".to_string(),
            service_name: "triton-inference-server".to_string(),
            start_time_unix_nano: start + ms_to_nanos(200),
            end_time_unix_nano: start + ms_to_nanos(380),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "model.name".to_string(),
                    value: "resnet152_imagenet".to_string(),
                },
                SpanAttribute {
                    key: "model.batch_size".to_string(),
                    value: "1".to_string(),
                },
                SpanAttribute {
                    key: "model.latency_ms".to_string(),
                    value: "178".to_string(),
                },
                SpanAttribute {
                    key: "prediction.top1".to_string(),
                    value: "golden_retriever".to_string(),
                },
                SpanAttribute {
                    key: "prediction.confidence".to_string(),
                    value: "0.94".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: detector_id,
            parent_span_id: Some(inference_id.clone()),
            name: "object_detector_yolov8".to_string(),
            service_name: "triton-inference-server".to_string(),
            start_time_unix_nano: start + ms_to_nanos(200),
            end_time_unix_nano: start + ms_to_nanos(520),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "model.name".to_string(),
                    value: "yolov8x".to_string(),
                },
                SpanAttribute {
                    key: "model.latency_ms".to_string(),
                    value: "318".to_string(),
                },
                SpanAttribute {
                    key: "detections.count".to_string(),
                    value: "7".to_string(),
                },
                SpanAttribute {
                    key: "detections.classes".to_string(),
                    value: "dog,person,car,tree".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: segmentation_id,
            parent_span_id: Some(inference_id.clone()),
            name: "semantic_segmentation_sam".to_string(),
            service_name: "triton-inference-server".to_string(),
            start_time_unix_nano: start + ms_to_nanos(200),
            end_time_unix_nano: start + ms_to_nanos(620),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "model.name".to_string(),
                    value: "segment-anything-vit-h".to_string(),
                },
                SpanAttribute {
                    key: "model.latency_ms".to_string(),
                    value: "418".to_string(),
                },
                SpanAttribute {
                    key: "segments.count".to_string(),
                    value: "12".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: ensemble_id,
            parent_span_id: Some(inference_id),
            name: "ensemble_fusion".to_string(),
            service_name: "triton-inference-server".to_string(),
            start_time_unix_nano: start + ms_to_nanos(630),
            end_time_unix_nano: start + ms_to_nanos(670),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "ensemble.strategy".to_string(),
                    value: "weighted_vote".to_string(),
                },
                SpanAttribute {
                    key: "ensemble.models".to_string(),
                    value: "3".to_string(),
                },
            ],
        },
        // Postprocessing
        Span {
            trace_id: trace_id.clone(),
            span_id: postprocess_id.clone(),
            parent_span_id: Some(request_id.clone()),
            name: "postprocess_results".to_string(),
            service_name: "postprocessing-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(690),
            end_time_unix_nano: start + ms_to_nanos(820),
            status: SpanStatus::Ok,
            attributes: vec![],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: nms_id,
            parent_span_id: Some(postprocess_id.clone()),
            name: "non_max_suppression".to_string(),
            service_name: "postprocessing-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(695),
            end_time_unix_nano: start + ms_to_nanos(750),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "nms.iou_threshold".to_string(),
                    value: "0.45".to_string(),
                },
                SpanAttribute {
                    key: "nms.boxes_before".to_string(),
                    value: "156".to_string(),
                },
                SpanAttribute {
                    key: "nms.boxes_after".to_string(),
                    value: "7".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: format_id,
            parent_span_id: Some(postprocess_id),
            name: "format_response".to_string(),
            service_name: "postprocessing-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(755),
            end_time_unix_nano: start + ms_to_nanos(810),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "response.format".to_string(),
                    value: "json".to_string(),
                },
                SpanAttribute {
                    key: "response.include_masks".to_string(),
                    value: "true".to_string(),
                },
            ],
        },
        // Auxiliary operations
        Span {
            trace_id: trace_id.clone(),
            span_id: cache_id,
            parent_span_id: Some(request_id.clone()),
            name: "cache_result".to_string(),
            service_name: "redis".to_string(),
            start_time_unix_nano: start + ms_to_nanos(825),
            end_time_unix_nano: start + ms_to_nanos(850),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "cache.key".to_string(),
                    value: "vision:img_12345:v2.3.1".to_string(),
                },
                SpanAttribute {
                    key: "cache.ttl".to_string(),
                    value: "3600".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: log_id,
            parent_span_id: Some(request_id),
            name: "log_inference_metrics".to_string(),
            service_name: "metrics-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(855),
            end_time_unix_nano: start + ms_to_nanos(880),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "metrics.p50_latency".to_string(),
                    value: "320ms".to_string(),
                },
                SpanAttribute {
                    key: "metrics.gpu_utilization".to_string(),
                    value: "78%".to_string(),
                },
            ],
        },
    ]
}

/// Mega distributed trace: 150+ spans across distributed search infrastructure
fn generate_mega_distributed_trace() -> Vec<Span> {
    let trace_id = generate_trace_id();
    let start = now_nanos();
    let mut spans = Vec::with_capacity(200);
    let mut rng = rand::rng();

    // Root span - distributed search query
    let root_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: root_id.clone(),
        parent_span_id: None,
        name: "POST /api/v2/search".to_string(),
        service_name: "search-gateway".to_string(),
        start_time_unix_nano: start,
        end_time_unix_nano: start + ms_to_nanos(2800),
        status: SpanStatus::Ok,
        attributes: vec![
            SpanAttribute {
                key: "http.method".to_string(),
                value: "POST".to_string(),
            },
            SpanAttribute {
                key: "http.status_code".to_string(),
                value: "200".to_string(),
            },
            SpanAttribute {
                key: "search.query".to_string(),
                value: "machine learning distributed systems".to_string(),
            },
            SpanAttribute {
                key: "search.results_total".to_string(),
                value: "847293".to_string(),
            },
            SpanAttribute {
                key: "search.results_returned".to_string(),
                value: "100".to_string(),
            },
        ],
    });

    // Authentication
    let auth_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: auth_id.clone(),
        parent_span_id: Some(root_id.clone()),
        name: "authenticate_request".to_string(),
        service_name: "auth-service".to_string(),
        start_time_unix_nano: start + ms_to_nanos(5),
        end_time_unix_nano: start + ms_to_nanos(45),
        status: SpanStatus::Ok,
        attributes: vec![
            SpanAttribute {
                key: "auth.method".to_string(),
                value: "api_key".to_string(),
            },
            SpanAttribute {
                key: "auth.tenant_id".to_string(),
                value: "tenant_acme_corp".to_string(),
            },
        ],
    });

    let jwt_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: jwt_id,
        parent_span_id: Some(auth_id.clone()),
        name: "verify_jwt".to_string(),
        service_name: "auth-service".to_string(),
        start_time_unix_nano: start + ms_to_nanos(10),
        end_time_unix_nano: start + ms_to_nanos(25),
        status: SpanStatus::Ok,
        attributes: vec![SpanAttribute {
            key: "jwt.issuer".to_string(),
            value: "auth.acme.com".to_string(),
        }],
    });

    let quota_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: quota_id,
        parent_span_id: Some(auth_id),
        name: "check_rate_limit".to_string(),
        service_name: "quota-service".to_string(),
        start_time_unix_nano: start + ms_to_nanos(28),
        end_time_unix_nano: start + ms_to_nanos(42),
        status: SpanStatus::Ok,
        attributes: vec![
            SpanAttribute {
                key: "quota.remaining".to_string(),
                value: "9847".to_string(),
            },
            SpanAttribute {
                key: "quota.limit".to_string(),
                value: "10000".to_string(),
            },
        ],
    });

    // Query parsing and planning
    let parse_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: parse_id.clone(),
        parent_span_id: Some(root_id.clone()),
        name: "parse_and_plan_query".to_string(),
        service_name: "query-planner".to_string(),
        start_time_unix_nano: start + ms_to_nanos(50),
        end_time_unix_nano: start + ms_to_nanos(180),
        status: SpanStatus::Ok,
        attributes: vec![
            SpanAttribute {
                key: "query.tokens".to_string(),
                value: "4".to_string(),
            },
            SpanAttribute {
                key: "query.filters".to_string(),
                value: "2".to_string(),
            },
        ],
    });

    let tokenize_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: tokenize_id,
        parent_span_id: Some(parse_id.clone()),
        name: "tokenize_query".to_string(),
        service_name: "query-planner".to_string(),
        start_time_unix_nano: start + ms_to_nanos(55),
        end_time_unix_nano: start + ms_to_nanos(75),
        status: SpanStatus::Ok,
        attributes: vec![SpanAttribute {
            key: "tokenizer".to_string(),
            value: "bpe_50k".to_string(),
        }],
    });

    let expand_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: expand_id,
        parent_span_id: Some(parse_id.clone()),
        name: "expand_synonyms".to_string(),
        service_name: "synonym-service".to_string(),
        start_time_unix_nano: start + ms_to_nanos(78),
        end_time_unix_nano: start + ms_to_nanos(105),
        status: SpanStatus::Ok,
        attributes: vec![SpanAttribute {
            key: "synonyms.added".to_string(),
            value: "7".to_string(),
        }],
    });

    let embed_query_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: embed_query_id,
        parent_span_id: Some(parse_id.clone()),
        name: "generate_query_embedding".to_string(),
        service_name: "embedding-service".to_string(),
        start_time_unix_nano: start + ms_to_nanos(80),
        end_time_unix_nano: start + ms_to_nanos(140),
        status: SpanStatus::Ok,
        attributes: vec![
            SpanAttribute {
                key: "model".to_string(),
                value: "e5-large-v2".to_string(),
            },
            SpanAttribute {
                key: "embedding.dim".to_string(),
                value: "1024".to_string(),
            },
        ],
    });

    let plan_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: plan_id,
        parent_span_id: Some(parse_id),
        name: "create_execution_plan".to_string(),
        service_name: "query-planner".to_string(),
        start_time_unix_nano: start + ms_to_nanos(145),
        end_time_unix_nano: start + ms_to_nanos(175),
        status: SpanStatus::Ok,
        attributes: vec![
            SpanAttribute {
                key: "plan.shards".to_string(),
                value: "16".to_string(),
            },
            SpanAttribute {
                key: "plan.strategy".to_string(),
                value: "scatter_gather".to_string(),
            },
        ],
    });

    // Distributed execution - scatter phase
    let scatter_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: scatter_id.clone(),
        parent_span_id: Some(root_id.clone()),
        name: "scatter_to_shards".to_string(),
        service_name: "search-coordinator".to_string(),
        start_time_unix_nano: start + ms_to_nanos(190),
        end_time_unix_nano: start + ms_to_nanos(2200),
        status: SpanStatus::Ok,
        attributes: vec![
            SpanAttribute {
                key: "shards.total".to_string(),
                value: "16".to_string(),
            },
            SpanAttribute {
                key: "shards.succeeded".to_string(),
                value: "16".to_string(),
            },
        ],
    });

    // Generate 16 shard queries in parallel, each with nested operations
    let num_shards = 16;
    let shard_services = [
        "search-node-us-east-1a",
        "search-node-us-east-1b",
        "search-node-us-west-2a",
        "search-node-us-west-2b",
        "search-node-eu-west-1a",
        "search-node-eu-west-1b",
        "search-node-eu-central-1a",
        "search-node-eu-central-1b",
        "search-node-ap-south-1a",
        "search-node-ap-south-1b",
        "search-node-ap-northeast-1a",
        "search-node-ap-northeast-1b",
        "search-node-sa-east-1a",
        "search-node-sa-east-1b",
        "search-node-af-south-1a",
        "search-node-af-south-1b",
    ];

    for shard_idx in 0..num_shards {
        let shard_start_offset = 200 + rng.random_range(0..50);
        let shard_duration = 800 + rng.random_range(0..600);
        let shard_id = generate_span_id();
        let service = shard_services[shard_idx];

        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: shard_id.clone(),
            parent_span_id: Some(scatter_id.clone()),
            name: format!("query_shard_{}", shard_idx),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(shard_start_offset),
            end_time_unix_nano: start + ms_to_nanos(shard_start_offset + shard_duration),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "shard.id".to_string(),
                    value: format!("shard_{}", shard_idx),
                },
                SpanAttribute {
                    key: "shard.docs_searched".to_string(),
                    value: format!("{}", 50000 + rng.random_range(0..20000)),
                },
                SpanAttribute {
                    key: "shard.hits".to_string(),
                    value: format!("{}", 1000 + rng.random_range(0..5000)),
                },
            ],
        });

        // Each shard has multiple nested operations
        // 1. Index lookup
        let index_lookup_id = generate_span_id();
        let index_start = shard_start_offset + 10;
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: index_lookup_id.clone(),
            parent_span_id: Some(shard_id.clone()),
            name: "inverted_index_lookup".to_string(),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(index_start),
            end_time_unix_nano: start + ms_to_nanos(index_start + 150 + rng.random_range(0..100)),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "index.segments".to_string(),
                value: format!("{}", 8 + rng.random_range(0..4)),
            }],
        });

        // 1a. Term dictionary lookup
        let term_dict_id = generate_span_id();
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: term_dict_id,
            parent_span_id: Some(index_lookup_id.clone()),
            name: "term_dictionary_seek".to_string(),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(index_start + 5),
            end_time_unix_nano: start + ms_to_nanos(index_start + 40),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "terms.matched".to_string(),
                value: "4".to_string(),
            }],
        });

        // 1b. Posting list read
        let posting_id = generate_span_id();
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: posting_id,
            parent_span_id: Some(index_lookup_id.clone()),
            name: "read_posting_lists".to_string(),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(index_start + 45),
            end_time_unix_nano: start + ms_to_nanos(index_start + 120),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "postings.bytes_read".to_string(),
                value: format!("{}", 1024 * 1024 + rng.random_range(0..512 * 1024)),
            }],
        });

        // 2. Vector search (parallel with text search)
        let vector_id = generate_span_id();
        let vector_start = shard_start_offset + 15;
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: vector_id.clone(),
            parent_span_id: Some(shard_id.clone()),
            name: "vector_similarity_search".to_string(),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(vector_start),
            end_time_unix_nano: start + ms_to_nanos(vector_start + 200 + rng.random_range(0..150)),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "vector.index".to_string(),
                    value: "hnsw".to_string(),
                },
                SpanAttribute {
                    key: "vector.ef_search".to_string(),
                    value: "128".to_string(),
                },
            ],
        });

        // 2a. HNSW graph traversal
        let hnsw_id = generate_span_id();
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: hnsw_id,
            parent_span_id: Some(vector_id.clone()),
            name: "hnsw_graph_search".to_string(),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(vector_start + 10),
            end_time_unix_nano: start + ms_to_nanos(vector_start + 180),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "hnsw.layers_visited".to_string(),
                    value: "4".to_string(),
                },
                SpanAttribute {
                    key: "hnsw.nodes_visited".to_string(),
                    value: format!("{}", 500 + rng.random_range(0..300)),
                },
            ],
        });

        // 3. Filter application
        let filter_id = generate_span_id();
        let filter_start = shard_start_offset + 280;
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: filter_id.clone(),
            parent_span_id: Some(shard_id.clone()),
            name: "apply_filters".to_string(),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(filter_start),
            end_time_unix_nano: start + ms_to_nanos(filter_start + 100 + rng.random_range(0..80)),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "filters.count".to_string(),
                value: "3".to_string(),
            }],
        });

        // 3a. Date range filter
        let date_filter_id = generate_span_id();
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: date_filter_id,
            parent_span_id: Some(filter_id.clone()),
            name: "filter_date_range".to_string(),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(filter_start + 5),
            end_time_unix_nano: start + ms_to_nanos(filter_start + 35),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "filter.type".to_string(),
                    value: "range".to_string(),
                },
                SpanAttribute {
                    key: "filter.field".to_string(),
                    value: "published_date".to_string(),
                },
            ],
        });

        // 3b. Category filter
        let cat_filter_id = generate_span_id();
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: cat_filter_id,
            parent_span_id: Some(filter_id),
            name: "filter_categories".to_string(),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(filter_start + 40),
            end_time_unix_nano: start + ms_to_nanos(filter_start + 85),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "filter.type".to_string(),
                    value: "terms".to_string(),
                },
                SpanAttribute {
                    key: "filter.field".to_string(),
                    value: "category".to_string(),
                },
            ],
        });

        // 4. Scoring
        let score_id = generate_span_id();
        let score_start = shard_start_offset + 400;
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: score_id.clone(),
            parent_span_id: Some(shard_id.clone()),
            name: "compute_scores".to_string(),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(score_start),
            end_time_unix_nano: start + ms_to_nanos(score_start + 200 + rng.random_range(0..100)),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "scorer".to_string(),
                value: "bm25_plus_vector".to_string(),
            }],
        });

        // 4a. BM25 scoring
        let bm25_id = generate_span_id();
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: bm25_id,
            parent_span_id: Some(score_id.clone()),
            name: "bm25_score".to_string(),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(score_start + 10),
            end_time_unix_nano: start + ms_to_nanos(score_start + 80),
            status: SpanStatus::Ok,
            attributes: vec![
                SpanAttribute {
                    key: "bm25.k1".to_string(),
                    value: "1.2".to_string(),
                },
                SpanAttribute {
                    key: "bm25.b".to_string(),
                    value: "0.75".to_string(),
                },
            ],
        });

        // 4b. Vector score
        let vec_score_id = generate_span_id();
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: vec_score_id,
            parent_span_id: Some(score_id.clone()),
            name: "vector_similarity_score".to_string(),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(score_start + 10),
            end_time_unix_nano: start + ms_to_nanos(score_start + 90),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "similarity".to_string(),
                value: "cosine".to_string(),
            }],
        });

        // 4c. Score fusion
        let fusion_id = generate_span_id();
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: fusion_id,
            parent_span_id: Some(score_id),
            name: "reciprocal_rank_fusion".to_string(),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(score_start + 95),
            end_time_unix_nano: start + ms_to_nanos(score_start + 150),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "rrf.k".to_string(),
                value: "60".to_string(),
            }],
        });

        // 5. Fetch documents
        let fetch_id = generate_span_id();
        let fetch_start = shard_start_offset + 620;
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: fetch_id.clone(),
            parent_span_id: Some(shard_id.clone()),
            name: "fetch_documents".to_string(),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(fetch_start),
            end_time_unix_nano: start + ms_to_nanos(fetch_start + 150 + rng.random_range(0..100)),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "docs.fetched".to_string(),
                value: "100".to_string(),
            }],
        });

        // 5a. Read from storage
        let storage_id = generate_span_id();
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: storage_id,
            parent_span_id: Some(fetch_id.clone()),
            name: "read_doc_store".to_string(),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(fetch_start + 10),
            end_time_unix_nano: start + ms_to_nanos(fetch_start + 100),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "storage.type".to_string(),
                value: "columnar".to_string(),
            }],
        });

        // 5b. Decompress
        let decompress_id = generate_span_id();
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: decompress_id,
            parent_span_id: Some(fetch_id),
            name: "decompress_lz4".to_string(),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(fetch_start + 105),
            end_time_unix_nano: start + ms_to_nanos(fetch_start + 140),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "compression.ratio".to_string(),
                value: "3.2".to_string(),
            }],
        });

        // 6. Highlight generation
        let highlight_id = generate_span_id();
        let highlight_start = shard_start_offset + 780;
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: highlight_id,
            parent_span_id: Some(shard_id),
            name: "generate_highlights".to_string(),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(highlight_start),
            end_time_unix_nano: start + ms_to_nanos(highlight_start + 50 + rng.random_range(0..30)),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "highlight.fragments".to_string(),
                value: "3".to_string(),
            }],
        });
    }

    // Gather phase - merge results
    let gather_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: gather_id.clone(),
        parent_span_id: Some(root_id.clone()),
        name: "gather_and_merge".to_string(),
        service_name: "search-coordinator".to_string(),
        start_time_unix_nano: start + ms_to_nanos(2210),
        end_time_unix_nano: start + ms_to_nanos(2500),
        status: SpanStatus::Ok,
        attributes: vec![SpanAttribute {
            key: "merge.strategy".to_string(),
            value: "top_k_heap".to_string(),
        }],
    });

    let merge_scores_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: merge_scores_id,
        parent_span_id: Some(gather_id.clone()),
        name: "merge_sorted_scores".to_string(),
        service_name: "search-coordinator".to_string(),
        start_time_unix_nano: start + ms_to_nanos(2220),
        end_time_unix_nano: start + ms_to_nanos(2350),
        status: SpanStatus::Ok,
        attributes: vec![
            SpanAttribute {
                key: "results.merged".to_string(),
                value: "1600".to_string(),
            },
            SpanAttribute {
                key: "results.kept".to_string(),
                value: "100".to_string(),
            },
        ],
    });

    let dedup_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: dedup_id,
        parent_span_id: Some(gather_id.clone()),
        name: "deduplicate_results".to_string(),
        service_name: "search-coordinator".to_string(),
        start_time_unix_nano: start + ms_to_nanos(2355),
        end_time_unix_nano: start + ms_to_nanos(2420),
        status: SpanStatus::Ok,
        attributes: vec![SpanAttribute {
            key: "dedup.removed".to_string(),
            value: "12".to_string(),
        }],
    });

    let facet_merge_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: facet_merge_id,
        parent_span_id: Some(gather_id),
        name: "merge_facet_counts".to_string(),
        service_name: "search-coordinator".to_string(),
        start_time_unix_nano: start + ms_to_nanos(2360),
        end_time_unix_nano: start + ms_to_nanos(2490),
        status: SpanStatus::Ok,
        attributes: vec![SpanAttribute {
            key: "facets.count".to_string(),
            value: "5".to_string(),
        }],
    });

    // Post-processing
    let postprocess_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: postprocess_id.clone(),
        parent_span_id: Some(root_id.clone()),
        name: "post_process_results".to_string(),
        service_name: "search-gateway".to_string(),
        start_time_unix_nano: start + ms_to_nanos(2510),
        end_time_unix_nano: start + ms_to_nanos(2700),
        status: SpanStatus::Ok,
        attributes: vec![],
    });

    let rerank_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: rerank_id,
        parent_span_id: Some(postprocess_id.clone()),
        name: "cross_encoder_rerank".to_string(),
        service_name: "reranker-service".to_string(),
        start_time_unix_nano: start + ms_to_nanos(2520),
        end_time_unix_nano: start + ms_to_nanos(2620),
        status: SpanStatus::Ok,
        attributes: vec![
            SpanAttribute {
                key: "reranker.model".to_string(),
                value: "cross-encoder-ms-marco".to_string(),
            },
            SpanAttribute {
                key: "reranker.top_k".to_string(),
                value: "100".to_string(),
            },
        ],
    });

    let personalize_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: personalize_id,
        parent_span_id: Some(postprocess_id.clone()),
        name: "apply_personalization".to_string(),
        service_name: "personalization-service".to_string(),
        start_time_unix_nano: start + ms_to_nanos(2625),
        end_time_unix_nano: start + ms_to_nanos(2680),
        status: SpanStatus::Ok,
        attributes: vec![SpanAttribute {
            key: "user.segment".to_string(),
            value: "power_user".to_string(),
        }],
    });

    // Response serialization
    let serialize_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: serialize_id,
        parent_span_id: Some(root_id.clone()),
        name: "serialize_response".to_string(),
        service_name: "search-gateway".to_string(),
        start_time_unix_nano: start + ms_to_nanos(2710),
        end_time_unix_nano: start + ms_to_nanos(2760),
        status: SpanStatus::Ok,
        attributes: vec![
            SpanAttribute {
                key: "response.size_bytes".to_string(),
                value: "245760".to_string(),
            },
            SpanAttribute {
                key: "response.format".to_string(),
                value: "json".to_string(),
            },
        ],
    });

    // Async logging/analytics
    let analytics_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: analytics_id,
        parent_span_id: Some(root_id),
        name: "log_search_analytics".to_string(),
        service_name: "analytics-service".to_string(),
        start_time_unix_nano: start + ms_to_nanos(2765),
        end_time_unix_nano: start + ms_to_nanos(2795),
        status: SpanStatus::Ok,
        attributes: vec![SpanAttribute {
            key: "analytics.latency_bucket".to_string(),
            value: "p95".to_string(),
        }],
    });

    spans
}
