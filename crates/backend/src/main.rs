//! Minitrace - OpenTelemetry Trace & Log Viewer Backend
//!
//! This is a simple trace and log viewer that can receive OpenTelemetry data
//! via OTLP HTTP endpoints and display them in a web UI.

use axum::{
    http::Request,
    routing::{get, post},
    Router,
};
use opentelemetry::trace::TracerProvider;
use opentelemetry::KeyValue;
use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
use opentelemetry_otlp::WithExportConfig;
use opentelemetry_sdk::{logs::LoggerProvider, trace::TracerProvider as SdkTracerProvider, Resource};
use std::{net::SocketAddr, time::Duration};
use tower_http::{
    classify::ServerErrorsFailureClass,
    cors::{Any, CorsLayer},
    trace::{DefaultOnRequest, DefaultOnResponse, TraceLayer},
};
use tracing::{info, info_span, Level, Span as TracingSpan};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod assets;
mod db;
mod demo;
mod handlers;
mod otlp;
mod otlp_logs;
mod state;

use assets::serve_static;
use demo::{generate_demo_logs, generate_demo_traces};
use handlers::{
    clear_logs, clear_traces, delete_log, delete_trace, get_log, get_trace, list_logs,
    list_traces, receive_otlp_logs, receive_otlp_traces,
};
use state::AppState;

/// Initialize OpenTelemetry tracing that sends to ourselves
fn init_tracing() {
    let resource = Resource::new(vec![KeyValue::new("service.name", "minitrace")]);

    // Create OTLP HTTP exporter for traces that sends to ourselves
    let trace_exporter = opentelemetry_otlp::SpanExporter::builder()
        .with_http()
        .with_endpoint("http://127.0.0.1:3000/v1/traces")
        .with_timeout(Duration::from_secs(3))
        .build()
        .expect("Failed to create OTLP trace exporter");

    // Build the tracer provider
    let tracer_provider = SdkTracerProvider::builder()
        .with_batch_exporter(trace_exporter, opentelemetry_sdk::runtime::Tokio)
        .with_resource(resource.clone())
        .build();

    let tracer = tracer_provider.tracer("minitrace");

    // Create the OpenTelemetry tracing layer for spans
    let otel_trace_layer = tracing_opentelemetry::layer().with_tracer(tracer);

    // Create OTLP HTTP exporter for logs that sends to ourselves
    let log_exporter = opentelemetry_otlp::LogExporter::builder()
        .with_http()
        .with_endpoint("http://127.0.0.1:3000/v1/logs")
        .with_timeout(Duration::from_secs(3))
        .build()
        .expect("Failed to create OTLP log exporter");

    // Build the logger provider
    let logger_provider = LoggerProvider::builder()
        .with_batch_exporter(log_exporter, opentelemetry_sdk::runtime::Tokio)
        .with_resource(resource)
        .build();

    // Create the OpenTelemetry logs layer that bridges tracing events to OTLP logs
    let otel_logs_layer = OpenTelemetryTracingBridge::new(&logger_provider);

    // Initialize tracing subscriber
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .with_target(true)
                .with_level(true),
        )
        .with(tracing_subscriber::EnvFilter::new("info,tower_http=debug"))
        .with(otel_trace_layer)
        .with(otel_logs_layer)
        .init();
}

/// Build the application router with all routes
fn build_router(state: AppState) -> Router {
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

    Router::new()
        // Trace API (for frontend)
        .route("/api/traces", get(list_traces))
        .route(
            "/api/traces/{trace_id}",
            get(get_trace).delete(delete_trace),
        )
        .route("/api/traces", axum::routing::delete(clear_traces))
        // Log API (for frontend)
        .route("/api/logs", get(list_logs))
        .route("/api/logs/{log_id}", get(get_log).delete(delete_log))
        .route("/api/logs", axum::routing::delete(clear_logs))
        // Demo data endpoints
        .route("/api/demo-traces", post(generate_demo_traces))
        .route("/api/demo-logs", post(generate_demo_logs))
        // OTLP receiver endpoints
        .route("/v1/traces", post(receive_otlp_traces))
        .route("/v1/logs", post(receive_otlp_logs))
        .layer(trace_layer)
        .layer(cors)
        .with_state(state)
        // Serve embedded frontend for all other routes
        .fallback(serve_static)
}

#[tokio::main]
async fn main() {
    // Initialize database
    let db_path = std::env::var("MINITRACE_DB_PATH").unwrap_or_else(|_| "minitrace.db".to_string());
    
    println!("Minitrace - OpenTelemetry Trace & Log Viewer");
    println!();
    println!("Initializing SQLite database at: {}", db_path);
    
    let db_pool = match db::init_db(&db_path).await {
        Ok(pool) => {
            println!("Database initialized successfully");
            pool
        }
        Err(e) => {
            eprintln!("Failed to initialize database: {}", e);
            std::process::exit(1);
        }
    };

    let state = AppState::new(db_pool);
    let app = build_router(state);

    let addr = SocketAddr::from(([127, 0, 0, 1], 3000));

    println!();
    println!("Server:             http://{}", addr);
    println!("OTLP traces:        http://{}/v1/traces", addr);
    println!("OTLP logs:          http://{}/v1/logs", addr);
    println!("Trace API:          http://{}/api/traces", addr);
    println!("Log API:            http://{}/api/logs", addr);
    println!();
    println!("Configure your application to send traces and logs to the OTLP endpoints.");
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
