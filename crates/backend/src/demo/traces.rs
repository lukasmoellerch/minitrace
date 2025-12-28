//! Demo trace generation for testing and demonstration

use axum::{
    extract::{Query, State},
    http::StatusCode,
};
use rand::Rng;
use serde::Deserialize;
use shared::{Span, SpanAttribute, SpanStatus};
use tracing::info;

use crate::handlers::store_spans;
use crate::state::AppState;

use super::{generate_span_id, generate_trace_id, ms_to_nanos, now_nanos};

/// Query parameters for demo trace generation
#[derive(Debug, Deserialize)]
pub struct DemoTracesQuery {
    pub count: Option<usize>,
}

/// Generate demo traces endpoint handler
pub async fn generate_demo_traces(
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

    store_spans(&state, all_spans).await;
    StatusCode::CREATED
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

/// Data pipeline trace: ETL with parallel processing
fn generate_data_pipeline_trace() -> Vec<Span> {
    let trace_id = generate_trace_id();
    let start = now_nanos();

    let pipeline_id = generate_span_id();
    let extract_id = generate_span_id();
    let s3_read1_id = generate_span_id();
    let s3_read2_id = generate_span_id();
    let transform_id = generate_span_id();
    let validate_id = generate_span_id();
    let load_id = generate_span_id();
    let warehouse_id = generate_span_id();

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
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: extract_id.clone(),
            parent_span_id: Some(pipeline_id.clone()),
            name: "extract_phase".to_string(),
            service_name: "data-orchestrator".to_string(),
            start_time_unix_nano: start + ms_to_nanos(10),
            end_time_unix_nano: start + ms_to_nanos(1200),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "phase".to_string(),
                value: "extract".to_string(),
            }],
        },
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
                    key: "s3.files_read".to_string(),
                    value: "43".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: s3_read2_id,
            parent_span_id: Some(extract_id),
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
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: transform_id.clone(),
            parent_span_id: Some(pipeline_id.clone()),
            name: "transform_phase".to_string(),
            service_name: "spark-cluster".to_string(),
            start_time_unix_nano: start + ms_to_nanos(1250),
            end_time_unix_nano: start + ms_to_nanos(3200),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "spark.executors".to_string(),
                value: "32".to_string(),
            }],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: validate_id,
            parent_span_id: Some(transform_id),
            name: "validate_schema".to_string(),
            service_name: "schema-registry".to_string(),
            start_time_unix_nano: start + ms_to_nanos(1950),
            end_time_unix_nano: start + ms_to_nanos(2100),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "schema.checks".to_string(),
                value: "47".to_string(),
            }],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: load_id.clone(),
            parent_span_id: Some(pipeline_id),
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
            parent_span_id: Some(load_id),
            name: "write_to_warehouse".to_string(),
            service_name: "snowflake".to_string(),
            start_time_unix_nano: start + ms_to_nanos(3260),
            end_time_unix_nano: start + ms_to_nanos(4100),
            status: SpanStatus::Ok,
            attributes: vec![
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
    ]
}

/// Distributed saga trace: Multi-service transaction
fn generate_distributed_saga_trace() -> Vec<Span> {
    let trace_id = generate_trace_id();
    let start = now_nanos();
    let mut rng = rand::rng();
    let has_failure = rng.random_bool(0.3);

    let saga_id = generate_span_id();
    let reserve_inventory_id = generate_span_id();
    let reserve_payment_id = generate_span_id();
    let create_shipment_id = generate_span_id();
    let comp_payment_id = generate_span_id();
    let comp_inventory_id = generate_span_id();
    let update_order_id = generate_span_id();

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
        Span {
            trace_id: trace_id.clone(),
            span_id: reserve_inventory_id.clone(),
            parent_span_id: Some(saga_id.clone()),
            name: "step_1_reserve_inventory".to_string(),
            service_name: "inventory-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(10),
            end_time_unix_nano: start + ms_to_nanos(180),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "saga.step".to_string(),
                value: "1".to_string(),
            }],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: reserve_payment_id.clone(),
            parent_span_id: Some(saga_id.clone()),
            name: "step_2_reserve_payment".to_string(),
            service_name: "payment-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(200),
            end_time_unix_nano: start + ms_to_nanos(550),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "saga.step".to_string(),
                value: "2".to_string(),
            }],
        },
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
                    key: if has_failure { "error" } else { "shipping.tracking" }.to_string(),
                    value: if has_failure {
                        "Carrier API timeout"
                    } else {
                        "794644790138"
                    }
                    .to_string(),
                },
            ],
        },
    ];

    if has_failure {
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: comp_payment_id,
            parent_span_id: Some(saga_id.clone()),
            name: "compensate_release_payment_hold".to_string(),
            service_name: "payment-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(900),
            end_time_unix_nano: start + ms_to_nanos(1200),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "saga.compensation".to_string(),
                value: "true".to_string(),
            }],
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
            attributes: vec![SpanAttribute {
                key: "saga.compensation".to_string(),
                value: "true".to_string(),
            }],
        });
    } else {
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: update_order_id,
            parent_span_id: Some(saga_id),
            name: "step_4_finalize_order".to_string(),
            service_name: "order-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(920),
            end_time_unix_nano: start + ms_to_nanos(1050),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "saga.step".to_string(),
                value: "4".to_string(),
            }],
        });
    }

    spans
}

/// ML inference trace: Model serving with preprocessing
fn generate_ml_inference_trace() -> Vec<Span> {
    let trace_id = generate_trace_id();
    let start = now_nanos();

    let request_id = generate_span_id();
    let preprocess_id = generate_span_id();
    let inference_id = generate_span_id();
    let classifier_id = generate_span_id();
    let detector_id = generate_span_id();
    let postprocess_id = generate_span_id();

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
                    key: "ml.model_version".to_string(),
                    value: "v2.3.1".to_string(),
                },
            ],
        },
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
            span_id: inference_id.clone(),
            parent_span_id: Some(request_id.clone()),
            name: "model_inference".to_string(),
            service_name: "triton-inference-server".to_string(),
            start_time_unix_nano: start + ms_to_nanos(190),
            end_time_unix_nano: start + ms_to_nanos(680),
            status: SpanStatus::Ok,
            attributes: vec![SpanAttribute {
                key: "triton.gpu".to_string(),
                value: "nvidia-a100-40gb".to_string(),
            }],
        },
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
                    key: "prediction.confidence".to_string(),
                    value: "0.94".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: detector_id,
            parent_span_id: Some(inference_id),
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
                    key: "detections.count".to_string(),
                    value: "7".to_string(),
                },
            ],
        },
        Span {
            trace_id: trace_id.clone(),
            span_id: postprocess_id,
            parent_span_id: Some(request_id),
            name: "postprocess_results".to_string(),
            service_name: "postprocessing-service".to_string(),
            start_time_unix_nano: start + ms_to_nanos(690),
            end_time_unix_nano: start + ms_to_nanos(820),
            status: SpanStatus::Ok,
            attributes: vec![],
        },
    ]
}

/// Mega distributed trace: 150+ spans across distributed search
fn generate_mega_distributed_trace() -> Vec<Span> {
    let trace_id = generate_trace_id();
    let start = now_nanos();
    let mut spans = Vec::with_capacity(200);
    let mut rng = rand::rng();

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
                key: "search.results_total".to_string(),
                value: "847293".to_string(),
            },
        ],
    });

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
        attributes: vec![SpanAttribute {
            key: "auth.method".to_string(),
            value: "api_key".to_string(),
        }],
    });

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
        attributes: vec![SpanAttribute {
            key: "shards.total".to_string(),
            value: "16".to_string(),
        }],
    });

    let shard_services = [
        "search-node-us-east-1a",
        "search-node-us-east-1b",
        "search-node-us-west-2a",
        "search-node-us-west-2b",
        "search-node-eu-west-1a",
        "search-node-eu-west-1b",
        "search-node-eu-central-1a",
        "search-node-eu-central-1b",
    ];

    for shard_idx in 0..8 {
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
            attributes: vec![SpanAttribute {
                key: "shard.id".to_string(),
                value: format!("shard_{}", shard_idx),
            }],
        });

        let index_lookup_id = generate_span_id();
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: index_lookup_id.clone(),
            parent_span_id: Some(shard_id.clone()),
            name: "inverted_index_lookup".to_string(),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(shard_start_offset + 10),
            end_time_unix_nano: start + ms_to_nanos(shard_start_offset + 150),
            status: SpanStatus::Ok,
            attributes: vec![],
        });

        let score_id = generate_span_id();
        spans.push(Span {
            trace_id: trace_id.clone(),
            span_id: score_id.clone(),
            parent_span_id: Some(shard_id.clone()),
            name: "compute_scores".to_string(),
            service_name: service.to_string(),
            start_time_unix_nano: start + ms_to_nanos(shard_start_offset + 200),
            end_time_unix_nano: start + ms_to_nanos(shard_start_offset + 400),
            status: SpanStatus::Ok,
            attributes: vec![],
        });
    }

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
        attributes: vec![],
    });

    let serialize_id = generate_span_id();
    spans.push(Span {
        trace_id: trace_id.clone(),
        span_id: serialize_id,
        parent_span_id: Some(root_id),
        name: "serialize_response".to_string(),
        service_name: "search-gateway".to_string(),
        start_time_unix_nano: start + ms_to_nanos(2710),
        end_time_unix_nano: start + ms_to_nanos(2760),
        status: SpanStatus::Ok,
        attributes: vec![SpanAttribute {
            key: "response.size_bytes".to_string(),
            value: "245760".to_string(),
        }],
    });

    spans
}
