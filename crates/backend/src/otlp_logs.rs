//! OTLP (OpenTelemetry Protocol) log receiver implementation
//!
//! Supports both protobuf and JSON formats for receiving logs.

use bytes::Bytes;
use opentelemetry_proto::tonic::collector::logs::v1::ExportLogsServiceRequest;
use prost::Message;
use shared::{LogAttribute, LogRecord, LogSeverity};

/// Parse OTLP protobuf format for logs
pub fn parse_otlp_logs_proto(body: &Bytes) -> Result<Vec<LogRecord>, String> {
    let request = ExportLogsServiceRequest::decode(body.as_ref())
        .map_err(|e| format!("Failed to decode protobuf: {}", e))?;

    Ok(convert_logs_request(request))
}

/// Parse OTLP JSON format for logs
pub fn parse_otlp_logs_json(body: &Bytes) -> Result<Vec<LogRecord>, String> {
    let request: ExportLogsServiceRequest =
        serde_json::from_slice(body).map_err(|e| format!("Failed to parse JSON: {}", e))?;

    Ok(convert_logs_request(request))
}

fn convert_logs_request(request: ExportLogsServiceRequest) -> Vec<LogRecord> {
    let mut logs = Vec::new();

    for resource_logs in request.resource_logs {
        // Extract service name from resource attributes
        let service_name = resource_logs
            .resource
            .as_ref()
            .map(|r| {
                r.attributes
                    .iter()
                    .find(|kv| kv.key == "service.name")
                    .and_then(|kv| {
                        kv.value.as_ref().and_then(|v| {
                            v.value.as_ref().and_then(|val| {
                                use opentelemetry_proto::tonic::common::v1::any_value::Value;
                                match val {
                                    Value::StringValue(s) => Some(s.clone()),
                                    _ => None,
                                }
                            })
                        })
                    })
                    .unwrap_or_else(|| "unknown".to_string())
            })
            .unwrap_or_else(|| "unknown".to_string());

        // Extract all resource attributes
        let resource_attributes: Vec<LogAttribute> = resource_logs
            .resource
            .as_ref()
            .map(|r| {
                r.attributes
                    .iter()
                    .map(|kv| LogAttribute {
                        key: kv.key.clone(),
                        value: kv
                            .value
                            .as_ref()
                            .map(format_any_value)
                            .unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default();

        for scope_logs in resource_logs.scope_logs {
            for log_record in scope_logs.log_records {
                let log = convert_proto_log_record(
                    log_record,
                    &service_name,
                    resource_attributes.clone(),
                );
                logs.push(log);
            }
        }
    }

    logs
}

fn convert_proto_log_record(
    proto_log: opentelemetry_proto::tonic::logs::v1::LogRecord,
    service_name: &str,
    resource_attributes: Vec<LogAttribute>,
) -> LogRecord {
    let trace_id = if proto_log.trace_id.is_empty() || proto_log.trace_id.iter().all(|&b| b == 0) {
        None
    } else {
        Some(hex_encode(&proto_log.trace_id))
    };

    let span_id = if proto_log.span_id.is_empty() || proto_log.span_id.iter().all(|&b| b == 0) {
        None
    } else {
        Some(hex_encode(&proto_log.span_id))
    };

    let severity = LogSeverity::from_number(proto_log.severity_number);
    let severity_text = if proto_log.severity_text.is_empty() {
        severity.as_str().to_string()
    } else {
        proto_log.severity_text
    };

    let body = proto_log
        .body
        .as_ref()
        .map(format_any_value)
        .unwrap_or_default();

    let attributes: Vec<LogAttribute> = proto_log
        .attributes
        .iter()
        .map(|kv| LogAttribute {
            key: kv.key.clone(),
            value: kv
                .value
                .as_ref()
                .map(format_any_value)
                .unwrap_or_default(),
        })
        .collect();

    // Generate a unique ID for this log record
    let id = generate_log_id(proto_log.time_unix_nano, &trace_id, &span_id, &body);

    LogRecord {
        id,
        timestamp_unix_nano: proto_log.time_unix_nano,
        observed_timestamp_unix_nano: proto_log.observed_time_unix_nano,
        severity,
        severity_text,
        body,
        service_name: service_name.to_string(),
        trace_id,
        span_id,
        attributes,
        resource_attributes,
    }
}

fn format_any_value(value: &opentelemetry_proto::tonic::common::v1::AnyValue) -> String {
    use opentelemetry_proto::tonic::common::v1::any_value::Value;
    match &value.value {
        Some(Value::StringValue(s)) => s.clone(),
        Some(Value::BoolValue(b)) => b.to_string(),
        Some(Value::IntValue(i)) => i.to_string(),
        Some(Value::DoubleValue(d)) => d.to_string(),
        Some(Value::ArrayValue(arr)) => {
            let items: Vec<String> = arr.values.iter().map(format_any_value).collect();
            format!("[{}]", items.join(", "))
        }
        Some(Value::KvlistValue(kvlist)) => {
            let items: Vec<String> = kvlist
                .values
                .iter()
                .map(|kv| {
                    let v = kv.value.as_ref().map(format_any_value).unwrap_or_default();
                    format!("{}={}", kv.key, v)
                })
                .collect();
            format!("{{{}}}", items.join(", "))
        }
        Some(Value::BytesValue(b)) => hex_encode(b),
        None => String::new(),
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

fn generate_log_id(
    timestamp: u64,
    trace_id: &Option<String>,
    span_id: &Option<String>,
    body: &str,
) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut hasher = DefaultHasher::new();
    timestamp.hash(&mut hasher);
    trace_id.hash(&mut hasher);
    span_id.hash(&mut hasher);
    body.hash(&mut hasher);
    // Add some randomness to ensure uniqueness
    rand::random::<u64>().hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}
