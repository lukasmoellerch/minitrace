//! OTLP (OpenTelemetry Protocol) trace receiver implementation
//!
//! Supports both protobuf and JSON formats for receiving traces.

use bytes::Bytes;
use opentelemetry_proto::tonic::collector::trace::v1::ExportTraceServiceRequest;
use prost::Message;
use shared::{Span, SpanAttribute, SpanStatus};

/// Parse OTLP protobuf format
pub fn parse_otlp_proto(body: &Bytes) -> Result<Vec<Span>, String> {
    let request = ExportTraceServiceRequest::decode(body.as_ref())
        .map_err(|e| format!("Failed to decode protobuf: {}", e))?;

    Ok(convert_request(request))
}

/// Parse OTLP JSON format
pub fn parse_otlp_json(body: &Bytes) -> Result<Vec<Span>, String> {
    let request: ExportTraceServiceRequest =
        serde_json::from_slice(body).map_err(|e| format!("Failed to parse JSON: {}", e))?;

    Ok(convert_request(request))
}

fn convert_request(request: ExportTraceServiceRequest) -> Vec<Span> {
    let mut spans = Vec::new();

    for resource_spans in request.resource_spans {
        let service_name = resource_spans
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

        for scope_spans in resource_spans.scope_spans {
            for proto_span in scope_spans.spans {
                let span = convert_proto_span(proto_span, &service_name);
                spans.push(span);
            }
        }
    }

    spans
}

fn convert_proto_span(
    proto_span: opentelemetry_proto::tonic::trace::v1::Span,
    service_name: &str,
) -> Span {
    let trace_id = hex_encode(&proto_span.trace_id);
    let span_id = hex_encode(&proto_span.span_id);
    let parent_span_id = if proto_span.parent_span_id.is_empty()
        || proto_span.parent_span_id.iter().all(|&b| b == 0)
    {
        None
    } else {
        Some(hex_encode(&proto_span.parent_span_id))
    };

    let status = proto_span
        .status
        .as_ref()
        .map(|s| match s.code() {
            opentelemetry_proto::tonic::trace::v1::status::StatusCode::Ok => SpanStatus::Ok,
            opentelemetry_proto::tonic::trace::v1::status::StatusCode::Error => SpanStatus::Error,
            _ => SpanStatus::Unset,
        })
        .unwrap_or(SpanStatus::Unset);

    let attributes: Vec<SpanAttribute> = proto_span
        .attributes
        .iter()
        .map(|kv| SpanAttribute {
            key: kv.key.clone(),
            value: kv
                .value
                .as_ref()
                .map(|v| format_any_value(v))
                .unwrap_or_default(),
        })
        .collect();

    Span {
        trace_id,
        span_id,
        parent_span_id,
        name: proto_span.name,
        service_name: service_name.to_string(),
        start_time_unix_nano: proto_span.start_time_unix_nano,
        end_time_unix_nano: proto_span.end_time_unix_nano,
        status,
        attributes,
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
                    let v = kv
                        .value
                        .as_ref()
                        .map(format_any_value)
                        .unwrap_or_default();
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
