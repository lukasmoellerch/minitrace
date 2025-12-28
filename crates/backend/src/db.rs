//! SQLite database module for storing traces and logs
//!
//! This module provides persistent storage using SQLite with async operations.

use shared::{LogAttribute, LogRecord, LogSeverity, Span, SpanAttribute, SpanStatus};
use sqlx::{sqlite::SqlitePoolOptions, Pool, Row, Sqlite};
use std::path::Path;

/// Database pool type alias
pub type DbPool = Pool<Sqlite>;

/// Initialize the database with the required schema
pub async fn init_db(db_path: &str) -> Result<DbPool, sqlx::Error> {
    // Create the database file if it doesn't exist
    if db_path != ":memory:" {
        if let Some(parent) = Path::new(db_path).parent() {
            if !parent.as_os_str().is_empty() {
                tokio::fs::create_dir_all(parent).await.ok();
            }
        }
    }

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect(&format!("sqlite:{}?mode=rwc", db_path))
        .await?;

    // Run migrations to create tables
    create_schema(&pool).await?;

    Ok(pool)
}

/// Create the database schema
async fn create_schema(pool: &DbPool) -> Result<(), sqlx::Error> {
    // Enable WAL mode for better concurrent performance
    sqlx::query("PRAGMA journal_mode=WAL;")
        .execute(pool)
        .await?;

    // Create spans table
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS spans (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            trace_id TEXT NOT NULL,
            span_id TEXT NOT NULL,
            parent_span_id TEXT,
            name TEXT NOT NULL,
            service_name TEXT NOT NULL,
            start_time_unix_nano INTEGER NOT NULL,
            end_time_unix_nano INTEGER NOT NULL,
            status TEXT NOT NULL,
            created_at INTEGER NOT NULL DEFAULT (unixepoch()),
            UNIQUE(trace_id, span_id)
        )
        "#,
    )
    .execute(pool)
    .await?;

    // Create span_attributes table
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS span_attributes (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            trace_id TEXT NOT NULL,
            span_id TEXT NOT NULL,
            key TEXT NOT NULL,
            value TEXT NOT NULL,
            FOREIGN KEY (trace_id, span_id) REFERENCES spans(trace_id, span_id) ON DELETE CASCADE
        )
        "#,
    )
    .execute(pool)
    .await?;

    // Create logs table
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS logs (
            id TEXT PRIMARY KEY,
            timestamp_unix_nano INTEGER NOT NULL,
            observed_timestamp_unix_nano INTEGER NOT NULL,
            severity INTEGER NOT NULL,
            severity_text TEXT NOT NULL,
            body TEXT NOT NULL,
            service_name TEXT NOT NULL,
            trace_id TEXT,
            span_id TEXT,
            created_at INTEGER NOT NULL DEFAULT (unixepoch())
        )
        "#,
    )
    .execute(pool)
    .await?;

    // Create log_attributes table
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS log_attributes (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            log_id TEXT NOT NULL,
            key TEXT NOT NULL,
            value TEXT NOT NULL,
            is_resource INTEGER NOT NULL DEFAULT 0,
            FOREIGN KEY (log_id) REFERENCES logs(id) ON DELETE CASCADE
        )
        "#,
    )
    .execute(pool)
    .await?;

    // Create indexes for better query performance
    sqlx::query("CREATE INDEX IF NOT EXISTS idx_spans_trace_id ON spans(trace_id)")
        .execute(pool)
        .await?;

    sqlx::query("CREATE INDEX IF NOT EXISTS idx_spans_start_time ON spans(start_time_unix_nano DESC)")
        .execute(pool)
        .await?;

    sqlx::query("CREATE INDEX IF NOT EXISTS idx_spans_service_name ON spans(service_name)")
        .execute(pool)
        .await?;

    sqlx::query("CREATE INDEX IF NOT EXISTS idx_span_attributes_span ON span_attributes(trace_id, span_id)")
        .execute(pool)
        .await?;

    sqlx::query("CREATE INDEX IF NOT EXISTS idx_logs_timestamp ON logs(timestamp_unix_nano DESC)")
        .execute(pool)
        .await?;

    sqlx::query("CREATE INDEX IF NOT EXISTS idx_logs_service_name ON logs(service_name)")
        .execute(pool)
        .await?;

    sqlx::query("CREATE INDEX IF NOT EXISTS idx_logs_trace_id ON logs(trace_id)")
        .execute(pool)
        .await?;

    sqlx::query("CREATE INDEX IF NOT EXISTS idx_log_attributes_log ON log_attributes(log_id)")
        .execute(pool)
        .await?;

    Ok(())
}

// ============ Span/Trace Operations ============

/// Store multiple spans in the database
pub async fn store_spans(pool: &DbPool, spans: Vec<Span>) -> Result<(), sqlx::Error> {
    for span in spans {
        // Insert or replace span
        sqlx::query(
            r#"
            INSERT OR REPLACE INTO spans 
            (trace_id, span_id, parent_span_id, name, service_name, start_time_unix_nano, end_time_unix_nano, status)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&span.trace_id)
        .bind(&span.span_id)
        .bind(&span.parent_span_id)
        .bind(&span.name)
        .bind(&span.service_name)
        .bind(span.start_time_unix_nano as i64)
        .bind(span.end_time_unix_nano as i64)
        .bind(status_to_string(&span.status))
        .execute(pool)
        .await?;

        // Delete existing attributes for this span (in case of replace)
        sqlx::query("DELETE FROM span_attributes WHERE trace_id = ? AND span_id = ?")
            .bind(&span.trace_id)
            .bind(&span.span_id)
            .execute(pool)
            .await?;

        // Insert attributes
        for attr in &span.attributes {
            sqlx::query(
                "INSERT INTO span_attributes (trace_id, span_id, key, value) VALUES (?, ?, ?, ?)",
            )
            .bind(&span.trace_id)
            .bind(&span.span_id)
            .bind(&attr.key)
            .bind(&attr.value)
            .execute(pool)
            .await?;
        }
    }

    Ok(())
}

/// Get all unique trace IDs with their basic info
pub async fn list_trace_ids(pool: &DbPool) -> Result<Vec<String>, sqlx::Error> {
    let rows = sqlx::query("SELECT DISTINCT trace_id FROM spans ORDER BY start_time_unix_nano DESC")
        .fetch_all(pool)
        .await?;

    Ok(rows.iter().map(|row| row.get("trace_id")).collect())
}

/// Get all spans for a specific trace
pub async fn get_spans_by_trace_id(pool: &DbPool, trace_id: &str) -> Result<Vec<Span>, sqlx::Error> {
    let span_rows = sqlx::query(
        r#"
        SELECT trace_id, span_id, parent_span_id, name, service_name, 
               start_time_unix_nano, end_time_unix_nano, status
        FROM spans 
        WHERE trace_id = ?
        ORDER BY start_time_unix_nano ASC
        "#,
    )
    .bind(trace_id)
    .fetch_all(pool)
    .await?;

    let mut spans = Vec::with_capacity(span_rows.len());

    for row in span_rows {
        let span_id: String = row.get("span_id");
        let trace_id_val: String = row.get("trace_id");

        // Fetch attributes for this span
        let attr_rows = sqlx::query(
            "SELECT key, value FROM span_attributes WHERE trace_id = ? AND span_id = ?",
        )
        .bind(&trace_id_val)
        .bind(&span_id)
        .fetch_all(pool)
        .await?;

        let attributes: Vec<SpanAttribute> = attr_rows
            .iter()
            .map(|attr_row| SpanAttribute {
                key: attr_row.get("key"),
                value: attr_row.get("value"),
            })
            .collect();

        let status_str: String = row.get("status");

        spans.push(Span {
            trace_id: trace_id_val,
            span_id,
            parent_span_id: row.get("parent_span_id"),
            name: row.get("name"),
            service_name: row.get("service_name"),
            start_time_unix_nano: row.get::<i64, _>("start_time_unix_nano") as u64,
            end_time_unix_nano: row.get::<i64, _>("end_time_unix_nano") as u64,
            status: string_to_status(&status_str),
            attributes,
        });
    }

    Ok(spans)
}

/// Delete a trace and all its spans
pub async fn delete_trace(pool: &DbPool, trace_id: &str) -> Result<bool, sqlx::Error> {
    // Delete attributes first (cascade should handle this, but being explicit)
    sqlx::query("DELETE FROM span_attributes WHERE trace_id = ?")
        .bind(trace_id)
        .execute(pool)
        .await?;

    let result = sqlx::query("DELETE FROM spans WHERE trace_id = ?")
        .bind(trace_id)
        .execute(pool)
        .await?;

    Ok(result.rows_affected() > 0)
}

/// Clear all traces
pub async fn clear_traces(pool: &DbPool) -> Result<u64, sqlx::Error> {
    sqlx::query("DELETE FROM span_attributes")
        .execute(pool)
        .await?;

    let result = sqlx::query("DELETE FROM spans").execute(pool).await?;

    Ok(result.rows_affected())
}

// ============ Log Operations ============

/// Store multiple logs in the database
pub async fn store_logs(pool: &DbPool, logs: Vec<LogRecord>) -> Result<(), sqlx::Error> {
    for log in logs {
        // Insert or replace log
        sqlx::query(
            r#"
            INSERT OR REPLACE INTO logs 
            (id, timestamp_unix_nano, observed_timestamp_unix_nano, severity, severity_text, 
             body, service_name, trace_id, span_id)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&log.id)
        .bind(log.timestamp_unix_nano as i64)
        .bind(log.observed_timestamp_unix_nano as i64)
        .bind(log.severity as i32)
        .bind(&log.severity_text)
        .bind(&log.body)
        .bind(&log.service_name)
        .bind(&log.trace_id)
        .bind(&log.span_id)
        .execute(pool)
        .await?;

        // Delete existing attributes for this log
        sqlx::query("DELETE FROM log_attributes WHERE log_id = ?")
            .bind(&log.id)
            .execute(pool)
            .await?;

        // Insert regular attributes
        for attr in &log.attributes {
            sqlx::query(
                "INSERT INTO log_attributes (log_id, key, value, is_resource) VALUES (?, ?, ?, 0)",
            )
            .bind(&log.id)
            .bind(&attr.key)
            .bind(&attr.value)
            .execute(pool)
            .await?;
        }

        // Insert resource attributes
        for attr in &log.resource_attributes {
            sqlx::query(
                "INSERT INTO log_attributes (log_id, key, value, is_resource) VALUES (?, ?, ?, 1)",
            )
            .bind(&log.id)
            .bind(&attr.key)
            .bind(&attr.value)
            .execute(pool)
            .await?;
        }
    }

    // Trim logs to keep only the most recent 10000
    trim_logs(pool, 10000).await?;

    Ok(())
}

/// Trim logs to keep only the most recent N entries
async fn trim_logs(pool: &DbPool, max_logs: i64) -> Result<(), sqlx::Error> {
    let count_row = sqlx::query("SELECT COUNT(*) as count FROM logs")
        .fetch_one(pool)
        .await?;

    let count: i64 = count_row.get("count");

    if count > max_logs {
        // Delete oldest logs
        sqlx::query(
            r#"
            DELETE FROM logs WHERE id IN (
                SELECT id FROM logs 
                ORDER BY timestamp_unix_nano ASC 
                LIMIT ?
            )
            "#,
        )
        .bind(count - max_logs)
        .execute(pool)
        .await?;
    }

    Ok(())
}

/// Get all logs ordered by timestamp
pub async fn list_logs(pool: &DbPool) -> Result<Vec<LogRecord>, sqlx::Error> {
    let log_rows = sqlx::query(
        r#"
        SELECT id, timestamp_unix_nano, observed_timestamp_unix_nano, severity, severity_text,
               body, service_name, trace_id, span_id
        FROM logs
        ORDER BY timestamp_unix_nano DESC
        "#,
    )
    .fetch_all(pool)
    .await?;

    let mut logs = Vec::with_capacity(log_rows.len());

    for row in log_rows {
        let log_id: String = row.get("id");

        // Fetch attributes for this log
        let attr_rows = sqlx::query(
            "SELECT key, value, is_resource FROM log_attributes WHERE log_id = ?",
        )
        .bind(&log_id)
        .fetch_all(pool)
        .await?;

        let mut attributes = Vec::new();
        let mut resource_attributes = Vec::new();

        for attr_row in attr_rows {
            let attr = LogAttribute {
                key: attr_row.get("key"),
                value: attr_row.get("value"),
            };
            let is_resource: i32 = attr_row.get("is_resource");
            if is_resource == 1 {
                resource_attributes.push(attr);
            } else {
                attributes.push(attr);
            }
        }

        let severity_num: i32 = row.get("severity");

        logs.push(LogRecord {
            id: log_id,
            timestamp_unix_nano: row.get::<i64, _>("timestamp_unix_nano") as u64,
            observed_timestamp_unix_nano: row.get::<i64, _>("observed_timestamp_unix_nano") as u64,
            severity: LogSeverity::from_number(severity_num),
            severity_text: row.get("severity_text"),
            body: row.get("body"),
            service_name: row.get("service_name"),
            trace_id: row.get("trace_id"),
            span_id: row.get("span_id"),
            attributes,
            resource_attributes,
        });
    }

    Ok(logs)
}

/// Get a single log by ID
pub async fn get_log_by_id(pool: &DbPool, log_id: &str) -> Result<Option<LogRecord>, sqlx::Error> {
    let row = sqlx::query(
        r#"
        SELECT id, timestamp_unix_nano, observed_timestamp_unix_nano, severity, severity_text,
               body, service_name, trace_id, span_id
        FROM logs
        WHERE id = ?
        "#,
    )
    .bind(log_id)
    .fetch_optional(pool)
    .await?;

    match row {
        Some(row) => {
            let log_id: String = row.get("id");

            // Fetch attributes
            let attr_rows = sqlx::query(
                "SELECT key, value, is_resource FROM log_attributes WHERE log_id = ?",
            )
            .bind(&log_id)
            .fetch_all(pool)
            .await?;

            let mut attributes = Vec::new();
            let mut resource_attributes = Vec::new();

            for attr_row in attr_rows {
                let attr = LogAttribute {
                    key: attr_row.get("key"),
                    value: attr_row.get("value"),
                };
                let is_resource: i32 = attr_row.get("is_resource");
                if is_resource == 1 {
                    resource_attributes.push(attr);
                } else {
                    attributes.push(attr);
                }
            }

            let severity_num: i32 = row.get("severity");

            Ok(Some(LogRecord {
                id: log_id,
                timestamp_unix_nano: row.get::<i64, _>("timestamp_unix_nano") as u64,
                observed_timestamp_unix_nano: row.get::<i64, _>("observed_timestamp_unix_nano")
                    as u64,
                severity: LogSeverity::from_number(severity_num),
                severity_text: row.get("severity_text"),
                body: row.get("body"),
                service_name: row.get("service_name"),
                trace_id: row.get("trace_id"),
                span_id: row.get("span_id"),
                attributes,
                resource_attributes,
            }))
        }
        None => Ok(None),
    }
}

/// Delete a log by ID
pub async fn delete_log(pool: &DbPool, log_id: &str) -> Result<bool, sqlx::Error> {
    // Delete attributes first
    sqlx::query("DELETE FROM log_attributes WHERE log_id = ?")
        .bind(log_id)
        .execute(pool)
        .await?;

    let result = sqlx::query("DELETE FROM logs WHERE id = ?")
        .bind(log_id)
        .execute(pool)
        .await?;

    Ok(result.rows_affected() > 0)
}

/// Clear all logs
pub async fn clear_logs(pool: &DbPool) -> Result<u64, sqlx::Error> {
    sqlx::query("DELETE FROM log_attributes")
        .execute(pool)
        .await?;

    let result = sqlx::query("DELETE FROM logs").execute(pool).await?;

    Ok(result.rows_affected())
}

// ============ Helper Functions ============

fn status_to_string(status: &SpanStatus) -> &'static str {
    match status {
        SpanStatus::Unset => "unset",
        SpanStatus::Ok => "ok",
        SpanStatus::Error => "error",
    }
}

fn string_to_status(s: &str) -> SpanStatus {
    match s {
        "ok" => SpanStatus::Ok,
        "error" => SpanStatus::Error,
        _ => SpanStatus::Unset,
    }
}
