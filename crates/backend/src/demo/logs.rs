//! Demo log generation for testing and demonstration

use axum::{
    extract::{Query, State},
    http::StatusCode,
};
use rand::Rng;
use serde::Deserialize;
use shared::{LogAttribute, LogRecord, LogSeverity};
use tracing::info;

use crate::handlers::store_logs;
use crate::state::AppState;

use super::{generate_log_id, generate_span_id, generate_trace_id, ms_to_nanos, now_nanos};

/// Query parameters for demo log generation
#[derive(Debug, Deserialize)]
pub struct DemoLogsQuery {
    pub count: Option<usize>,
}

/// Generate demo logs endpoint handler
pub async fn generate_demo_logs(
    State(state): State<AppState>,
    Query(query): Query<DemoLogsQuery>,
) -> StatusCode {
    let count = query.count.unwrap_or(20);
    info!(count = count, "generating demo logs");

    let mut all_logs = Vec::new();

    for i in 0..count {
        let log_type = i % 10;
        let logs = match log_type {
            0 => generate_api_request_logs(),
            1 => generate_database_logs(),
            2 => generate_error_logs(),
            3 => generate_auth_logs(),
            4 => generate_cache_logs(),
            5 => generate_queue_logs(),
            6 => generate_startup_logs(),
            7 => generate_http_logs(),
            8 => generate_debug_logs(),
            _ => generate_mixed_severity_logs(),
        };
        all_logs.extend(logs);
    }

    store_logs(&state, all_logs).await;
    StatusCode::CREATED
}

/// API request logs with trace correlation
fn generate_api_request_logs() -> Vec<LogRecord> {
    let trace_id = generate_trace_id();
    let span_id = generate_span_id();
    let start = now_nanos();

    vec![
        LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start,
            observed_timestamp_unix_nano: start + 1000,
            severity: LogSeverity::Info,
            severity_text: "INFO".to_string(),
            body: "Received POST /api/users request".to_string(),
            service_name: "api-gateway".to_string(),
            trace_id: Some(trace_id.clone()),
            span_id: Some(span_id.clone()),
            attributes: vec![
                LogAttribute {
                    key: "http.method".to_string(),
                    value: "POST".to_string(),
                },
                LogAttribute {
                    key: "http.path".to_string(),
                    value: "/api/users".to_string(),
                },
                LogAttribute {
                    key: "request.id".to_string(),
                    value: format!("req_{}", generate_span_id()),
                },
            ],
            resource_attributes: vec![
                LogAttribute {
                    key: "service.name".to_string(),
                    value: "api-gateway".to_string(),
                },
                LogAttribute {
                    key: "service.version".to_string(),
                    value: "1.2.3".to_string(),
                },
            ],
        },
        LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start + ms_to_nanos(5),
            observed_timestamp_unix_nano: start + ms_to_nanos(5) + 1000,
            severity: LogSeverity::Debug,
            severity_text: "DEBUG".to_string(),
            body: "Validating request payload".to_string(),
            service_name: "api-gateway".to_string(),
            trace_id: Some(trace_id.clone()),
            span_id: Some(span_id.clone()),
            attributes: vec![LogAttribute {
                key: "validation.schema".to_string(),
                value: "UserCreateRequest".to_string(),
            }],
            resource_attributes: vec![LogAttribute {
                key: "service.name".to_string(),
                value: "api-gateway".to_string(),
            }],
        },
        LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start + ms_to_nanos(120),
            observed_timestamp_unix_nano: start + ms_to_nanos(120) + 1000,
            severity: LogSeverity::Info,
            severity_text: "INFO".to_string(),
            body: "Request completed successfully".to_string(),
            service_name: "api-gateway".to_string(),
            trace_id: Some(trace_id),
            span_id: Some(span_id),
            attributes: vec![
                LogAttribute {
                    key: "http.status_code".to_string(),
                    value: "201".to_string(),
                },
                LogAttribute {
                    key: "response.time_ms".to_string(),
                    value: "120".to_string(),
                },
            ],
            resource_attributes: vec![LogAttribute {
                key: "service.name".to_string(),
                value: "api-gateway".to_string(),
            }],
        },
    ]
}

/// Database operation logs
fn generate_database_logs() -> Vec<LogRecord> {
    let trace_id = generate_trace_id();
    let span_id = generate_span_id();
    let start = now_nanos();
    let mut rng = rand::rng();
    let query_time: u64 = rng.random_range(5..50);

    vec![
        LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start,
            observed_timestamp_unix_nano: start + 1000,
            severity: LogSeverity::Debug,
            severity_text: "DEBUG".to_string(),
            body: "Executing SQL query: SELECT * FROM users WHERE id = $1".to_string(),
            service_name: "user-service".to_string(),
            trace_id: Some(trace_id.clone()),
            span_id: Some(span_id.clone()),
            attributes: vec![
                LogAttribute {
                    key: "db.system".to_string(),
                    value: "postgresql".to_string(),
                },
                LogAttribute {
                    key: "db.statement".to_string(),
                    value: "SELECT * FROM users WHERE id = $1".to_string(),
                },
                LogAttribute {
                    key: "db.name".to_string(),
                    value: "users_db".to_string(),
                },
            ],
            resource_attributes: vec![LogAttribute {
                key: "service.name".to_string(),
                value: "user-service".to_string(),
            }],
        },
        LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start + ms_to_nanos(query_time),
            observed_timestamp_unix_nano: start + ms_to_nanos(query_time) + 1000,
            severity: LogSeverity::Info,
            severity_text: "INFO".to_string(),
            body: format!("Query executed in {}ms, returned 1 row", query_time),
            service_name: "user-service".to_string(),
            trace_id: Some(trace_id),
            span_id: Some(span_id),
            attributes: vec![
                LogAttribute {
                    key: "db.rows_affected".to_string(),
                    value: "1".to_string(),
                },
                LogAttribute {
                    key: "db.duration_ms".to_string(),
                    value: query_time.to_string(),
                },
            ],
            resource_attributes: vec![LogAttribute {
                key: "service.name".to_string(),
                value: "user-service".to_string(),
            }],
        },
    ]
}

/// Error logs
fn generate_error_logs() -> Vec<LogRecord> {
    let trace_id = generate_trace_id();
    let span_id = generate_span_id();
    let start = now_nanos();

    vec![
        LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start,
            observed_timestamp_unix_nano: start + 1000,
            severity: LogSeverity::Error,
            severity_text: "ERROR".to_string(),
            body: "Failed to connect to database: Connection refused".to_string(),
            service_name: "user-service".to_string(),
            trace_id: Some(trace_id.clone()),
            span_id: Some(span_id.clone()),
            attributes: vec![
                LogAttribute {
                    key: "error.type".to_string(),
                    value: "ConnectionError".to_string(),
                },
                LogAttribute {
                    key: "error.message".to_string(),
                    value: "Connection refused".to_string(),
                },
                LogAttribute {
                    key: "db.host".to_string(),
                    value: "db.internal:5432".to_string(),
                },
            ],
            resource_attributes: vec![LogAttribute {
                key: "service.name".to_string(),
                value: "user-service".to_string(),
            }],
        },
        LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start + ms_to_nanos(100),
            observed_timestamp_unix_nano: start + ms_to_nanos(100) + 1000,
            severity: LogSeverity::Warn,
            severity_text: "WARN".to_string(),
            body: "Retrying database connection (attempt 2/3)".to_string(),
            service_name: "user-service".to_string(),
            trace_id: Some(trace_id.clone()),
            span_id: Some(span_id.clone()),
            attributes: vec![
                LogAttribute {
                    key: "retry.attempt".to_string(),
                    value: "2".to_string(),
                },
                LogAttribute {
                    key: "retry.max".to_string(),
                    value: "3".to_string(),
                },
            ],
            resource_attributes: vec![LogAttribute {
                key: "service.name".to_string(),
                value: "user-service".to_string(),
            }],
        },
        LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start + ms_to_nanos(300),
            observed_timestamp_unix_nano: start + ms_to_nanos(300) + 1000,
            severity: LogSeverity::Fatal,
            severity_text: "FATAL".to_string(),
            body: "Database connection failed after all retries, service unhealthy".to_string(),
            service_name: "user-service".to_string(),
            trace_id: Some(trace_id),
            span_id: Some(span_id),
            attributes: vec![
                LogAttribute {
                    key: "error.fatal".to_string(),
                    value: "true".to_string(),
                },
                LogAttribute {
                    key: "service.status".to_string(),
                    value: "unhealthy".to_string(),
                },
            ],
            resource_attributes: vec![LogAttribute {
                key: "service.name".to_string(),
                value: "user-service".to_string(),
            }],
        },
    ]
}

/// Authentication logs
fn generate_auth_logs() -> Vec<LogRecord> {
    let trace_id = generate_trace_id();
    let span_id = generate_span_id();
    let start = now_nanos();
    let mut rng = rand::rng();

    let success = rng.random_bool(0.8);
    let user_id = format!("usr_{}", rng.random_range(10000..99999));

    if success {
        vec![
            LogRecord {
                id: generate_log_id(),
                timestamp_unix_nano: start,
                observed_timestamp_unix_nano: start + 1000,
                severity: LogSeverity::Info,
                severity_text: "INFO".to_string(),
                body: format!("Authentication successful for user {}", user_id),
                service_name: "auth-service".to_string(),
                trace_id: Some(trace_id.clone()),
                span_id: Some(span_id.clone()),
                attributes: vec![
                    LogAttribute {
                        key: "auth.user_id".to_string(),
                        value: user_id.clone(),
                    },
                    LogAttribute {
                        key: "auth.method".to_string(),
                        value: "JWT".to_string(),
                    },
                    LogAttribute {
                        key: "auth.success".to_string(),
                        value: "true".to_string(),
                    },
                ],
                resource_attributes: vec![LogAttribute {
                    key: "service.name".to_string(),
                    value: "auth-service".to_string(),
                }],
            },
            LogRecord {
                id: generate_log_id(),
                timestamp_unix_nano: start + ms_to_nanos(5),
                observed_timestamp_unix_nano: start + ms_to_nanos(5) + 1000,
                severity: LogSeverity::Debug,
                severity_text: "DEBUG".to_string(),
                body: "Token claims validated successfully".to_string(),
                service_name: "auth-service".to_string(),
                trace_id: Some(trace_id),
                span_id: Some(span_id),
                attributes: vec![
                    LogAttribute {
                        key: "token.exp".to_string(),
                        value: "2024-12-31T23:59:59Z".to_string(),
                    },
                    LogAttribute {
                        key: "token.iss".to_string(),
                        value: "auth.example.com".to_string(),
                    },
                ],
                resource_attributes: vec![LogAttribute {
                    key: "service.name".to_string(),
                    value: "auth-service".to_string(),
                }],
            },
        ]
    } else {
        vec![LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start,
            observed_timestamp_unix_nano: start + 1000,
            severity: LogSeverity::Warn,
            severity_text: "WARN".to_string(),
            body: "Authentication failed: Invalid credentials".to_string(),
            service_name: "auth-service".to_string(),
            trace_id: Some(trace_id),
            span_id: Some(span_id),
            attributes: vec![
                LogAttribute {
                    key: "auth.user_id".to_string(),
                    value: user_id,
                },
                LogAttribute {
                    key: "auth.failure_reason".to_string(),
                    value: "invalid_credentials".to_string(),
                },
                LogAttribute {
                    key: "auth.success".to_string(),
                    value: "false".to_string(),
                },
            ],
            resource_attributes: vec![LogAttribute {
                key: "service.name".to_string(),
                value: "auth-service".to_string(),
            }],
        }]
    }
}

/// Cache operation logs
fn generate_cache_logs() -> Vec<LogRecord> {
    let trace_id = generate_trace_id();
    let span_id = generate_span_id();
    let start = now_nanos();
    let mut rng = rand::rng();

    let cache_hit = rng.random_bool(0.7);
    let cache_key = format!("user:{}", rng.random_range(1000..9999));

    if cache_hit {
        vec![LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start,
            observed_timestamp_unix_nano: start + 1000,
            severity: LogSeverity::Debug,
            severity_text: "DEBUG".to_string(),
            body: format!("Cache HIT for key: {}", cache_key),
            service_name: "cache-service".to_string(),
            trace_id: Some(trace_id),
            span_id: Some(span_id),
            attributes: vec![
                LogAttribute {
                    key: "cache.hit".to_string(),
                    value: "true".to_string(),
                },
                LogAttribute {
                    key: "cache.key".to_string(),
                    value: cache_key,
                },
                LogAttribute {
                    key: "cache.ttl_remaining_s".to_string(),
                    value: rng.random_range(60..3600).to_string(),
                },
            ],
            resource_attributes: vec![LogAttribute {
                key: "service.name".to_string(),
                value: "cache-service".to_string(),
            }],
        }]
    } else {
        vec![
            LogRecord {
                id: generate_log_id(),
                timestamp_unix_nano: start,
                observed_timestamp_unix_nano: start + 1000,
                severity: LogSeverity::Debug,
                severity_text: "DEBUG".to_string(),
                body: format!("Cache MISS for key: {}", cache_key),
                service_name: "cache-service".to_string(),
                trace_id: Some(trace_id.clone()),
                span_id: Some(span_id.clone()),
                attributes: vec![
                    LogAttribute {
                        key: "cache.hit".to_string(),
                        value: "false".to_string(),
                    },
                    LogAttribute {
                        key: "cache.key".to_string(),
                        value: cache_key.clone(),
                    },
                ],
                resource_attributes: vec![LogAttribute {
                    key: "service.name".to_string(),
                    value: "cache-service".to_string(),
                }],
            },
            LogRecord {
                id: generate_log_id(),
                timestamp_unix_nano: start + ms_to_nanos(50),
                observed_timestamp_unix_nano: start + ms_to_nanos(50) + 1000,
                severity: LogSeverity::Debug,
                severity_text: "DEBUG".to_string(),
                body: format!("Cache SET for key: {} with TTL 3600s", cache_key),
                service_name: "cache-service".to_string(),
                trace_id: Some(trace_id),
                span_id: Some(span_id),
                attributes: vec![
                    LogAttribute {
                        key: "cache.operation".to_string(),
                        value: "SET".to_string(),
                    },
                    LogAttribute {
                        key: "cache.key".to_string(),
                        value: cache_key,
                    },
                    LogAttribute {
                        key: "cache.ttl_s".to_string(),
                        value: "3600".to_string(),
                    },
                ],
                resource_attributes: vec![LogAttribute {
                    key: "service.name".to_string(),
                    value: "cache-service".to_string(),
                }],
            },
        ]
    }
}

/// Message queue logs
fn generate_queue_logs() -> Vec<LogRecord> {
    let trace_id = generate_trace_id();
    let span_id = generate_span_id();
    let start = now_nanos();
    let mut rng = rand::rng();

    let message_id = format!("msg_{}", generate_span_id());
    let queue_name = ["orders", "notifications", "events", "analytics"][rng.random_range(0..4)];

    vec![
        LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start,
            observed_timestamp_unix_nano: start + 1000,
            severity: LogSeverity::Info,
            severity_text: "INFO".to_string(),
            body: format!("Published message {} to queue {}", message_id, queue_name),
            service_name: "message-broker".to_string(),
            trace_id: Some(trace_id.clone()),
            span_id: Some(span_id.clone()),
            attributes: vec![
                LogAttribute {
                    key: "messaging.message_id".to_string(),
                    value: message_id.clone(),
                },
                LogAttribute {
                    key: "messaging.destination".to_string(),
                    value: queue_name.to_string(),
                },
                LogAttribute {
                    key: "messaging.system".to_string(),
                    value: "rabbitmq".to_string(),
                },
            ],
            resource_attributes: vec![LogAttribute {
                key: "service.name".to_string(),
                value: "message-broker".to_string(),
            }],
        },
        LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start + ms_to_nanos(15),
            observed_timestamp_unix_nano: start + ms_to_nanos(15) + 1000,
            severity: LogSeverity::Info,
            severity_text: "INFO".to_string(),
            body: format!("Message {} consumed from queue {}", message_id, queue_name),
            service_name: "worker-service".to_string(),
            trace_id: Some(trace_id),
            span_id: Some(span_id),
            attributes: vec![
                LogAttribute {
                    key: "messaging.message_id".to_string(),
                    value: message_id,
                },
                LogAttribute {
                    key: "messaging.operation".to_string(),
                    value: "receive".to_string(),
                },
                LogAttribute {
                    key: "messaging.consumer_id".to_string(),
                    value: format!("consumer_{}", rng.random_range(1..10)),
                },
            ],
            resource_attributes: vec![LogAttribute {
                key: "service.name".to_string(),
                value: "worker-service".to_string(),
            }],
        },
    ]
}

/// Service startup logs
fn generate_startup_logs() -> Vec<LogRecord> {
    let start = now_nanos();
    let services = ["api-gateway", "user-service", "auth-service", "cache-service"];
    let mut rng = rand::rng();
    let service = services[rng.random_range(0..services.len())];

    vec![
        LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start,
            observed_timestamp_unix_nano: start + 1000,
            severity: LogSeverity::Info,
            severity_text: "INFO".to_string(),
            body: format!("Starting {} v1.2.3", service),
            service_name: service.to_string(),
            trace_id: None,
            span_id: None,
            attributes: vec![
                LogAttribute {
                    key: "service.version".to_string(),
                    value: "1.2.3".to_string(),
                },
                LogAttribute {
                    key: "environment".to_string(),
                    value: "production".to_string(),
                },
            ],
            resource_attributes: vec![LogAttribute {
                key: "service.name".to_string(),
                value: service.to_string(),
            }],
        },
        LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start + ms_to_nanos(500),
            observed_timestamp_unix_nano: start + ms_to_nanos(500) + 1000,
            severity: LogSeverity::Info,
            severity_text: "INFO".to_string(),
            body: "Database connection pool initialized".to_string(),
            service_name: service.to_string(),
            trace_id: None,
            span_id: None,
            attributes: vec![
                LogAttribute {
                    key: "pool.size".to_string(),
                    value: "10".to_string(),
                },
                LogAttribute {
                    key: "pool.max".to_string(),
                    value: "50".to_string(),
                },
            ],
            resource_attributes: vec![LogAttribute {
                key: "service.name".to_string(),
                value: service.to_string(),
            }],
        },
        LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start + ms_to_nanos(1200),
            observed_timestamp_unix_nano: start + ms_to_nanos(1200) + 1000,
            severity: LogSeverity::Info,
            severity_text: "INFO".to_string(),
            body: format!("{} started successfully, listening on :8080", service),
            service_name: service.to_string(),
            trace_id: None,
            span_id: None,
            attributes: vec![
                LogAttribute {
                    key: "server.port".to_string(),
                    value: "8080".to_string(),
                },
                LogAttribute {
                    key: "startup.duration_ms".to_string(),
                    value: "1200".to_string(),
                },
            ],
            resource_attributes: vec![LogAttribute {
                key: "service.name".to_string(),
                value: service.to_string(),
            }],
        },
    ]
}

/// HTTP access logs
fn generate_http_logs() -> Vec<LogRecord> {
    let start = now_nanos();
    let mut rng = rand::rng();

    let methods = ["GET", "POST", "PUT", "DELETE"];
    let paths = [
        "/api/users",
        "/api/orders",
        "/api/products",
        "/health",
        "/metrics",
    ];
    let status_codes = [200, 201, 204, 400, 401, 404, 500];
    let method = methods[rng.random_range(0..methods.len())];
    let path = paths[rng.random_range(0..paths.len())];
    let status = status_codes[rng.random_range(0..status_codes.len())];
    let duration = rng.random_range(5..500);

    let severity = if status >= 500 {
        LogSeverity::Error
    } else if status >= 400 {
        LogSeverity::Warn
    } else {
        LogSeverity::Info
    };

    vec![LogRecord {
        id: generate_log_id(),
        timestamp_unix_nano: start,
        observed_timestamp_unix_nano: start + 1000,
        severity,
        severity_text: severity.as_str().to_string(),
        body: format!("{} {} {} {}ms", method, path, status, duration),
        service_name: "api-gateway".to_string(),
        trace_id: Some(generate_trace_id()),
        span_id: Some(generate_span_id()),
        attributes: vec![
            LogAttribute {
                key: "http.method".to_string(),
                value: method.to_string(),
            },
            LogAttribute {
                key: "http.path".to_string(),
                value: path.to_string(),
            },
            LogAttribute {
                key: "http.status_code".to_string(),
                value: status.to_string(),
            },
            LogAttribute {
                key: "http.duration_ms".to_string(),
                value: duration.to_string(),
            },
            LogAttribute {
                key: "http.client_ip".to_string(),
                value: format!("192.168.1.{}", rng.random_range(1..255)),
            },
        ],
        resource_attributes: vec![LogAttribute {
            key: "service.name".to_string(),
            value: "api-gateway".to_string(),
        }],
    }]
}

/// Debug/trace level logs
fn generate_debug_logs() -> Vec<LogRecord> {
    let trace_id = generate_trace_id();
    let span_id = generate_span_id();
    let start = now_nanos();

    vec![
        LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start,
            observed_timestamp_unix_nano: start + 1000,
            severity: LogSeverity::Trace,
            severity_text: "TRACE".to_string(),
            body: "Entering function processRequest".to_string(),
            service_name: "user-service".to_string(),
            trace_id: Some(trace_id.clone()),
            span_id: Some(span_id.clone()),
            attributes: vec![
                LogAttribute {
                    key: "code.function".to_string(),
                    value: "processRequest".to_string(),
                },
                LogAttribute {
                    key: "code.filepath".to_string(),
                    value: "src/handlers/user.rs".to_string(),
                },
                LogAttribute {
                    key: "code.lineno".to_string(),
                    value: "42".to_string(),
                },
            ],
            resource_attributes: vec![LogAttribute {
                key: "service.name".to_string(),
                value: "user-service".to_string(),
            }],
        },
        LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start + ms_to_nanos(1),
            observed_timestamp_unix_nano: start + ms_to_nanos(1) + 1000,
            severity: LogSeverity::Debug,
            severity_text: "DEBUG".to_string(),
            body: "Request payload validated successfully".to_string(),
            service_name: "user-service".to_string(),
            trace_id: Some(trace_id.clone()),
            span_id: Some(span_id.clone()),
            attributes: vec![LogAttribute {
                key: "validation.result".to_string(),
                value: "success".to_string(),
            }],
            resource_attributes: vec![LogAttribute {
                key: "service.name".to_string(),
                value: "user-service".to_string(),
            }],
        },
        LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start + ms_to_nanos(10),
            observed_timestamp_unix_nano: start + ms_to_nanos(10) + 1000,
            severity: LogSeverity::Trace,
            severity_text: "TRACE".to_string(),
            body: "Exiting function processRequest".to_string(),
            service_name: "user-service".to_string(),
            trace_id: Some(trace_id),
            span_id: Some(span_id),
            attributes: vec![
                LogAttribute {
                    key: "code.function".to_string(),
                    value: "processRequest".to_string(),
                },
                LogAttribute {
                    key: "function.duration_us".to_string(),
                    value: "10000".to_string(),
                },
            ],
            resource_attributes: vec![LogAttribute {
                key: "service.name".to_string(),
                value: "user-service".to_string(),
            }],
        },
    ]
}

/// Mixed severity logs
fn generate_mixed_severity_logs() -> Vec<LogRecord> {
    let start = now_nanos();
    let mut rng = rand::rng();

    let severities = [
        (LogSeverity::Trace, "TRACE", "Processing batch item 1 of 100"),
        (
            LogSeverity::Debug,
            "DEBUG",
            "Loaded configuration from environment",
        ),
        (
            LogSeverity::Info,
            "INFO",
            "Scheduled task completed successfully",
        ),
        (
            LogSeverity::Warn,
            "WARN",
            "High memory usage detected: 85%",
        ),
        (
            LogSeverity::Error,
            "ERROR",
            "Failed to send email notification",
        ),
    ];

    severities
        .iter()
        .enumerate()
        .map(|(i, (severity, severity_text, body))| LogRecord {
            id: generate_log_id(),
            timestamp_unix_nano: start + ms_to_nanos(i as u64 * 100),
            observed_timestamp_unix_nano: start + ms_to_nanos(i as u64 * 100) + 1000,
            severity: *severity,
            severity_text: severity_text.to_string(),
            body: body.to_string(),
            service_name: "worker-service".to_string(),
            trace_id: if rng.random_bool(0.5) {
                Some(generate_trace_id())
            } else {
                None
            },
            span_id: None,
            attributes: vec![LogAttribute {
                key: "worker.id".to_string(),
                value: format!("worker-{}", rng.random_range(1..10)),
            }],
            resource_attributes: vec![LogAttribute {
                key: "service.name".to_string(),
                value: "worker-service".to_string(),
            }],
        })
        .collect()
}
