use shared::Span;
use std::collections::{HashMap, HashSet};

pub fn format_relative_time(timestamp_ns: u64) -> String {
    let now_ms = js_sys::Date::now() as u64;
    let timestamp_ms = timestamp_ns / 1_000_000;

    // If timestamp seems invalid (before year 2000), return unknown
    // Year 2000 in ms = 946684800000
    if timestamp_ms < 946_684_800_000 {
        return "-".to_string();
    }

    if timestamp_ms > now_ms {
        return "just now".to_string();
    }

    let diff_ms = now_ms - timestamp_ms;
    let diff_secs = diff_ms / 1000;
    let diff_mins = diff_secs / 60;
    let diff_hours = diff_mins / 60;
    let diff_days = diff_hours / 24;

    if diff_secs < 5 {
        "just now".to_string()
    } else if diff_secs < 60 {
        format!("{}s ago", diff_secs)
    } else if diff_mins < 60 {
        format!("{}m ago", diff_mins)
    } else if diff_hours < 24 {
        format!("{}h ago", diff_hours)
    } else {
        format!("{}d ago", diff_days)
    }
}

/// Get the best available timestamp from a log record (primary or observed)
pub fn get_log_timestamp(timestamp_unix_nano: u64, observed_timestamp_unix_nano: u64) -> u64 {
    // If primary timestamp is valid (after year 2000), use it
    // Year 2000 in nanoseconds = 946684800000000000
    if timestamp_unix_nano >= 946_684_800_000_000_000 {
        timestamp_unix_nano
    } else if observed_timestamp_unix_nano >= 946_684_800_000_000_000 {
        observed_timestamp_unix_nano
    } else {
        // Fallback to current time if both are invalid
        (js_sys::Date::now() as u64) * 1_000_000
    }
}

pub fn format_timestamp(timestamp_ns: u64) -> String {
    let date = js_sys::Date::new_0();
    date.set_time((timestamp_ns / 1_000_000) as f64);
    
    let year = date.get_full_year();
    let month = date.get_month() + 1;
    let day = date.get_date();
    let hours = date.get_hours();
    let minutes = date.get_minutes();
    let seconds = date.get_seconds();
    let ms = date.get_milliseconds();
    
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        year, month, day, hours, minutes, seconds, ms
    )
}

pub fn format_duration(ms: f64) -> String {
    if ms < 0.001 {
        format!("{:.0}ns", ms * 1_000_000.0)
    } else if ms < 1.0 {
        format!("{:.0}µs", ms * 1000.0)
    } else if ms < 1000.0 {
        format!("{:.2}ms", ms)
    } else {
        format!("{:.2}s", ms / 1000.0)
    }
}

pub fn format_time_label(ns: f64) -> String {
    if ns < 1000.0 {
        format!("{:.0}ns", ns)
    } else if ns < 1_000_000.0 {
        format!("{:.1}µs", ns / 1000.0)
    } else if ns < 1_000_000_000.0 {
        format!("{:.2}ms", ns / 1_000_000.0)
    } else {
        format!("{:.2}s", ns / 1_000_000_000.0)
    }
}

pub fn build_flame_rows(spans: &[Span], trace_start: u64, _trace_end: u64) -> Vec<Vec<Span>> {
    let mut sorted: Vec<_> = spans.to_vec();
    sorted.sort_by_key(|s| s.start_time_unix_nano);

    let mut rows: Vec<Vec<Span>> = vec![];

    for span in sorted {
        let mut placed = false;
        for row in &mut rows {
            let last_end = row
                .last()
                .map(|s| s.end_time_unix_nano)
                .unwrap_or(trace_start);
            if span.start_time_unix_nano >= last_end {
                row.push(span.clone());
                placed = true;
                break;
            }
        }
        if !placed {
            rows.push(vec![span]);
        }
    }
    rows
}

pub fn build_waterfall_spans(spans: &[Span]) -> Vec<(Span, usize)> {
    let mut result = vec![];
    let mut span_map: HashMap<String, Vec<Span>> = HashMap::new();

    for span in spans {
        let parent = span.parent_span_id.clone().unwrap_or_default();
        span_map.entry(parent).or_default().push(span.clone());
    }

    fn collect(
        span_id: &str,
        depth: usize,
        map: &HashMap<String, Vec<Span>>,
        out: &mut Vec<(Span, usize)>,
    ) {
        if let Some(children) = map.get(span_id) {
            let mut sorted = children.clone();
            sorted.sort_by_key(|s| s.start_time_unix_nano);
            for span in sorted {
                out.push((span.clone(), depth));
                collect(&span.span_id, depth + 1, map, out);
            }
        }
    }

    collect("", 0, &span_map, &mut result);
    result
}

pub fn compute_has_children(spans: &[(Span, usize)]) -> HashSet<String> {
    let mut has_children = HashSet::new();
    for span in spans {
        if let Some(parent_id) = &span.0.parent_span_id {
            has_children.insert(parent_id.clone());
        }
    }
    has_children
}

pub fn filter_collapsed_spans(
    spans: &[(Span, usize)],
    collapsed: &HashSet<String>,
) -> Vec<(Span, usize)> {
    let mut result = vec![];
    let mut skip_depth: Option<usize> = None;

    for (span, depth) in spans {
        if let Some(sd) = skip_depth {
            if *depth > sd {
                continue;
            } else {
                skip_depth = None;
            }
        }

        result.push((span.clone(), *depth));

        if collapsed.contains(&span.span_id) {
            skip_depth = Some(*depth);
        }
    }

    result
}

pub fn find_span_at(
    rows: &[Vec<Span>],
    x: f64,
    y: f64,
    width: f64,
    row_height: f64,
    trace_start: u64,
    trace_end: u64,
    scroll_y: f64,
) -> Option<String> {
    let duration = (trace_end - trace_start) as f64;
    if duration <= 0.0 {
        return None;
    }

    // Must match top_padding (16.0) + 30.0 from draw_timeline
    let top_padding = 16.0;
    let spans_y_start = top_padding + 30.0;

    // Don't allow clicking in the header area
    if y < spans_y_start {
        return None;
    }

    // Account for scroll offset when calculating row index
    let row_idx = ((y - spans_y_start + scroll_y) / row_height).floor() as i64;
    if row_idx < 0 || row_idx as usize >= rows.len() {
        return None;
    }
    let row_idx = row_idx as usize;

    for span in &rows[row_idx] {
        let span_start = (span.start_time_unix_nano - trace_start) as f64;
        let span_duration = (span.end_time_unix_nano - span.start_time_unix_nano) as f64;

        let sx = (span_start / duration) * width;
        let sw = (span_duration / duration) * width;
        let sw = sw.max(2.0);

        if x >= sx && x <= sx + sw {
            return Some(span.span_id.clone());
        }
    }
    None
}
