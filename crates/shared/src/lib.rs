use serde::{Deserialize, Serialize};

// ============ Pagination Types ============

/// Pagination parameters for list queries
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PaginationParams {
    /// Number of items to skip (offset-based pagination)
    #[serde(default)]
    pub offset: usize,
    /// Maximum number of items to return
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    100
}

/// Paginated response wrapper
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaginatedResponse<T> {
    /// The items for this page
    pub items: Vec<T>,
    /// Total number of items matching the query
    pub total: usize,
    /// Current offset
    pub offset: usize,
    /// Limit used for this query
    pub limit: usize,
    /// Whether there are more items after this page
    pub has_more: bool,
}

impl<T> PaginatedResponse<T> {
    pub fn new(items: Vec<T>, total: usize, offset: usize, limit: usize) -> Self {
        let has_more = offset + items.len() < total;
        Self {
            items,
            total,
            offset,
            limit,
            has_more,
        }
    }
}

// ============ Trace Types ============

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Span {
    pub trace_id: String,
    pub span_id: String,
    pub parent_span_id: Option<String>,
    pub name: String,
    pub service_name: String,
    pub start_time_unix_nano: u64,
    pub end_time_unix_nano: u64,
    pub status: SpanStatus,
    pub attributes: Vec<SpanAttribute>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SpanAttribute {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum SpanStatus {
    Unset,
    Ok,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Trace {
    pub trace_id: String,
    pub spans: Vec<Span>,
    pub start_time: u64,
    pub end_time: u64,
    pub root_span_name: String,
    pub service_name: String,
    pub span_count: usize,
    pub duration_ms: f64,
}

// ============ Log Types ============

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LogRecord {
    /// Unique identifier for this log record
    pub id: String,
    /// Timestamp in nanoseconds since Unix epoch
    pub timestamp_unix_nano: u64,
    /// Observed timestamp (when the log was collected)
    pub observed_timestamp_unix_nano: u64,
    /// Severity level
    pub severity: LogSeverity,
    /// Severity text (original string representation)
    pub severity_text: String,
    /// Log message body
    pub body: String,
    /// Service name from resource attributes
    pub service_name: String,
    /// Trace ID if this log is correlated with a trace
    pub trace_id: Option<String>,
    /// Span ID if this log is correlated with a span
    pub span_id: Option<String>,
    /// Log attributes
    pub attributes: Vec<LogAttribute>,
    /// Resource attributes
    pub resource_attributes: Vec<LogAttribute>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LogAttribute {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogSeverity {
    Unspecified = 0,
    Trace = 1,
    Trace2 = 2,
    Trace3 = 3,
    Trace4 = 4,
    Debug = 5,
    Debug2 = 6,
    Debug3 = 7,
    Debug4 = 8,
    Info = 9,
    Info2 = 10,
    Info3 = 11,
    Info4 = 12,
    Warn = 13,
    Warn2 = 14,
    Warn3 = 15,
    Warn4 = 16,
    Error = 17,
    Error2 = 18,
    Error3 = 19,
    Error4 = 20,
    Fatal = 21,
    Fatal2 = 22,
    Fatal3 = 23,
    Fatal4 = 24,
}

impl LogSeverity {
    pub fn from_number(n: i32) -> Self {
        match n {
            1 => LogSeverity::Trace,
            2 => LogSeverity::Trace2,
            3 => LogSeverity::Trace3,
            4 => LogSeverity::Trace4,
            5 => LogSeverity::Debug,
            6 => LogSeverity::Debug2,
            7 => LogSeverity::Debug3,
            8 => LogSeverity::Debug4,
            9 => LogSeverity::Info,
            10 => LogSeverity::Info2,
            11 => LogSeverity::Info3,
            12 => LogSeverity::Info4,
            13 => LogSeverity::Warn,
            14 => LogSeverity::Warn2,
            15 => LogSeverity::Warn3,
            16 => LogSeverity::Warn4,
            17 => LogSeverity::Error,
            18 => LogSeverity::Error2,
            19 => LogSeverity::Error3,
            20 => LogSeverity::Error4,
            21 => LogSeverity::Fatal,
            22 => LogSeverity::Fatal2,
            23 => LogSeverity::Fatal3,
            24 => LogSeverity::Fatal4,
            _ => LogSeverity::Unspecified,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            LogSeverity::Unspecified => "UNSPECIFIED",
            LogSeverity::Trace | LogSeverity::Trace2 | LogSeverity::Trace3 | LogSeverity::Trace4 => "TRACE",
            LogSeverity::Debug | LogSeverity::Debug2 | LogSeverity::Debug3 | LogSeverity::Debug4 => "DEBUG",
            LogSeverity::Info | LogSeverity::Info2 | LogSeverity::Info3 | LogSeverity::Info4 => "INFO",
            LogSeverity::Warn | LogSeverity::Warn2 | LogSeverity::Warn3 | LogSeverity::Warn4 => "WARN",
            LogSeverity::Error | LogSeverity::Error2 | LogSeverity::Error3 | LogSeverity::Error4 => "ERROR",
            LogSeverity::Fatal | LogSeverity::Fatal2 | LogSeverity::Fatal3 | LogSeverity::Fatal4 => "FATAL",
        }
    }

    pub fn is_error_or_above(&self) -> bool {
        matches!(
            self,
            LogSeverity::Error
                | LogSeverity::Error2
                | LogSeverity::Error3
                | LogSeverity::Error4
                | LogSeverity::Fatal
                | LogSeverity::Fatal2
                | LogSeverity::Fatal3
                | LogSeverity::Fatal4
        )
    }
}

impl std::fmt::Display for LogSeverity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

// ============ Search Types ============

/// Search query with parsed operators for advanced filtering
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct SearchQuery {
    /// Raw text search (matches any field)
    pub text: Option<String>,
    /// Filter by service name
    pub service: Option<String>,
    /// Filter by trace ID
    pub trace_id: Option<String>,
    /// Filter by span ID
    pub span_id: Option<String>,
    /// Filter by operation/span name
    pub operation: Option<String>,
    /// Filter by log severity level (e.g., "error", "warn", "info")
    pub level: Option<String>,
    /// Filter by attribute key=value
    pub attributes: Vec<(String, String)>,
    /// Filter by minimum duration in milliseconds
    pub duration_min: Option<f64>,
    /// Filter by maximum duration in milliseconds
    pub duration_max: Option<f64>,
    /// Filter by status (ok, error, unset)
    pub status: Option<String>,
}

impl SearchQuery {
    /// Parse a search query string into structured SearchQuery
    /// Supports operators like:
    /// - service:name
    /// - level:error
    /// - trace:abc123
    /// - span:def456
    /// - operation:GET
    /// - status:error
    /// - duration:>100
    /// - duration:<500
    /// - attr.key:value
    /// - Plain text (matches any field)
    pub fn parse(query: &str) -> Self {
        let mut result = SearchQuery::default();
        let mut text_parts = Vec::new();

        // Split by whitespace but respect quoted strings
        let tokens = tokenize_query(query);

        for token in tokens {
            if let Some((op, value)) = parse_operator(&token) {
                match op.to_lowercase().as_str() {
                    "service" | "svc" => result.service = Some(value),
                    "trace" | "trace_id" | "traceid" => result.trace_id = Some(value),
                    "span" | "span_id" | "spanid" => result.span_id = Some(value),
                    "operation" | "op" | "name" => result.operation = Some(value),
                    "level" | "severity" | "sev" => result.level = Some(value),
                    "status" => result.status = Some(value),
                    "duration" => {
                        if let Some(stripped) = value.strip_prefix('>') {
                            if let Ok(ms) = stripped.parse::<f64>() {
                                result.duration_min = Some(ms);
                            }
                        } else if let Some(stripped) = value.strip_prefix('<') {
                            if let Ok(ms) = stripped.parse::<f64>() {
                                result.duration_max = Some(ms);
                            }
                        } else if let Ok(ms) = value.parse::<f64>() {
                            // Exact match: set both min and max
                            result.duration_min = Some(ms);
                            result.duration_max = Some(ms);
                        }
                    }
                    attr_key if attr_key.starts_with("attr.") => {
                        let key = attr_key.strip_prefix("attr.").unwrap_or(attr_key);
                        result.attributes.push((key.to_string(), value));
                    }
                    _ => {
                        // Unknown operator, treat as text
                        text_parts.push(token);
                    }
                }
            } else {
                text_parts.push(token);
            }
        }

        if !text_parts.is_empty() {
            result.text = Some(text_parts.join(" "));
        }

        result
    }

    /// Check if this is an empty query (no filters)
    pub fn is_empty(&self) -> bool {
        self.text.is_none()
            && self.service.is_none()
            && self.trace_id.is_none()
            && self.span_id.is_none()
            && self.operation.is_none()
            && self.level.is_none()
            && self.attributes.is_empty()
            && self.duration_min.is_none()
            && self.duration_max.is_none()
            && self.status.is_none()
    }
}

/// Tokenize a query string, respecting quoted strings
fn tokenize_query(query: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut quote_char = '"';

    for ch in query.chars() {
        match ch {
            '"' | '\'' if !in_quotes => {
                in_quotes = true;
                quote_char = ch;
            }
            c if c == quote_char && in_quotes => {
                in_quotes = false;
            }
            ' ' if !in_quotes => {
                if !current.is_empty() {
                    tokens.push(current.clone());
                    current.clear();
                }
            }
            _ => {
                current.push(ch);
            }
        }
    }

    if !current.is_empty() {
        tokens.push(current);
    }

    tokens
}

/// Parse an operator:value pair from a token
fn parse_operator(token: &str) -> Option<(String, String)> {
    if let Some(colon_pos) = token.find(':') {
        let op = &token[..colon_pos];
        let value = &token[colon_pos + 1..];
        if !op.is_empty() && !value.is_empty() {
            return Some((op.to_string(), value.to_string()));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_search_query_parse_empty() {
        let query = SearchQuery::parse("");
        assert!(query.is_empty());
    }

    #[test]
    fn test_search_query_parse_text_only() {
        let query = SearchQuery::parse("hello world");
        assert_eq!(query.text, Some("hello world".to_string()));
        assert!(query.service.is_none());
    }

    #[test]
    fn test_search_query_parse_service() {
        let query = SearchQuery::parse("service:api-gateway");
        assert_eq!(query.service, Some("api-gateway".to_string()));
        assert!(query.text.is_none());
    }

    #[test]
    fn test_search_query_parse_level() {
        let query = SearchQuery::parse("level:error");
        assert_eq!(query.level, Some("error".to_string()));
    }

    #[test]
    fn test_search_query_parse_duration_min() {
        let query = SearchQuery::parse("duration:>100");
        assert_eq!(query.duration_min, Some(100.0));
        assert!(query.duration_max.is_none());
    }

    #[test]
    fn test_search_query_parse_duration_max() {
        let query = SearchQuery::parse("duration:<500");
        assert_eq!(query.duration_max, Some(500.0));
        assert!(query.duration_min.is_none());
    }

    #[test]
    fn test_search_query_parse_attribute() {
        let query = SearchQuery::parse("attr.http.method:GET");
        assert_eq!(query.attributes, vec![("http.method".to_string(), "GET".to_string())]);
    }

    #[test]
    fn test_search_query_parse_combined() {
        let query = SearchQuery::parse("service:api level:error database");
        assert_eq!(query.service, Some("api".to_string()));
        assert_eq!(query.level, Some("error".to_string()));
        assert_eq!(query.text, Some("database".to_string()));
    }

    #[test]
    fn test_search_query_parse_quoted() {
        let query = SearchQuery::parse("service:\"my-service\" \"error message\"");
        assert_eq!(query.service, Some("my-service".to_string()));
        assert_eq!(query.text, Some("error message".to_string()));
    }

    #[test]
    fn test_log_severity_from_number() {
        assert_eq!(LogSeverity::from_number(9), LogSeverity::Info);
        assert_eq!(LogSeverity::from_number(17), LogSeverity::Error);
        assert_eq!(LogSeverity::from_number(21), LogSeverity::Fatal);
        assert_eq!(LogSeverity::from_number(0), LogSeverity::Unspecified);
    }

    #[test]
    fn test_log_severity_as_str() {
        assert_eq!(LogSeverity::Info.as_str(), "INFO");
        assert_eq!(LogSeverity::Error.as_str(), "ERROR");
        assert_eq!(LogSeverity::Warn.as_str(), "WARN");
        assert_eq!(LogSeverity::Debug.as_str(), "DEBUG");
    }

    #[test]
    fn test_log_severity_is_error_or_above() {
        assert!(LogSeverity::Error.is_error_or_above());
        assert!(LogSeverity::Fatal.is_error_or_above());
        assert!(!LogSeverity::Warn.is_error_or_above());
        assert!(!LogSeverity::Info.is_error_or_above());
    }
}
