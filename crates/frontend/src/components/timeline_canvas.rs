use shared::{Span, SpanStatus, Trace};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{
    CanvasRenderingContext2d, HtmlCanvasElement, MouseEvent, ResizeObserver, WheelEvent,
};
use yew::prelude::*;

use crate::constants::{lighten_color, service_color, BG_PRIMARY, ERROR_COLOR, TEXT_SECONDARY};
use crate::utils::{build_flame_rows, find_span_at, format_time_label};

#[derive(Properties, PartialEq)]
pub struct TimelineCanvasProps {
    pub trace: Trace,
    pub hovered_span: Option<String>,
    pub on_hover: Callback<Option<String>>,
    pub on_select: Callback<Option<Span>>,
}

#[function_component(TimelineCanvas)]
pub fn timeline_canvas(props: &TimelineCanvasProps) -> Html {
    let canvas_ref = use_node_ref();
    let trace = props.trace.clone();
    let hovered = props.hovered_span.clone();
    let on_hover = props.on_hover.clone();
    let on_select = props.on_select.clone();

    // Zoom/pan state: visible time window
    let view_start = use_state(|| trace.start_time);
    let view_end = use_state(|| trace.end_time);

    // Vertical scroll state
    let scroll_y = use_state(|| 0.0_f64);

    // Drag state for panning (horizontal) and scrolling (vertical)
    let is_dragging = use_state(|| false);
    let drag_start_x = use_state(|| 0.0_f64);
    let drag_start_y = use_state(|| 0.0_f64);
    let drag_start_view = use_state(|| (0_u64, 0_u64));
    let drag_start_scroll_y = use_state(|| 0.0_f64);

    // Mouse cursor position for vertical line
    let mouse_x = use_state(|| None::<f64>);

    // Canvas size state - updated by ResizeObserver to trigger re-renders
    let canvas_size = use_state(|| (0.0_f64, 0.0_f64));

    // Set up ResizeObserver to re-render on resize
    {
        let canvas_ref = canvas_ref.clone();
        let canvas_size = canvas_size.clone();
        use_effect_with(canvas_ref.clone(), move |_| {
            let observer: Option<ResizeObserver> = None;
            let closure: Option<Closure<dyn FnMut(js_sys::Array)>> = None;

            if let Some(canvas) = canvas_ref.cast::<HtmlCanvasElement>() {
                let size_state = canvas_size.clone();
                let cb = Closure::wrap(Box::new(move |entries: js_sys::Array| {
                    if let Some(entry) = entries.get(0).dyn_ref::<web_sys::ResizeObserverEntry>() {
                        let rect = entry.content_rect();
                        size_state.set((rect.width(), rect.height()));
                    }
                }) as Box<dyn FnMut(js_sys::Array)>);

                if let Ok(obs) = ResizeObserver::new(cb.as_ref().unchecked_ref()) {
                    obs.observe(&canvas);
                    // Store for cleanup - leak intentionally to keep alive
                    // In a real app you'd use a more sophisticated approach
                    std::mem::forget(cb);
                    std::mem::forget(obs);
                }
            }

            move || {
                // Cleanup would disconnect observer, but we leaked it above
                drop(observer);
                drop(closure);
            }
        });
    }

    // Reset view when trace changes
    {
        let view_start = view_start.clone();
        let view_end = view_end.clone();
        let scroll_y = scroll_y.clone();
        let trace_id = trace.trace_id.clone();
        let trace_start = trace.start_time;
        let trace_end = trace.end_time;
        use_effect_with(trace_id, move |_| {
            view_start.set(trace_start);
            view_end.set(trace_end);
            scroll_y.set(0.0);
            || ()
        });
    }

    // Build flame graph rows
    let rows = build_flame_rows(&trace.spans, trace.start_time, trace.end_time);
    let row_height = 24.0;

    {
        let canvas_ref = canvas_ref.clone();
        let hovered = hovered.clone();
        let rows = rows.clone();
        let trace_start = trace.start_time;
        let view_start_val = *view_start;
        let view_end_val = *view_end;
        let scroll_y_val = *scroll_y;
        let mouse_x_val = *mouse_x;
        let canvas_size_val = *canvas_size;
        use_effect_with(
            (
                trace.trace_id.clone(),
                hovered.clone(),
                view_start_val,
                view_end_val,
                scroll_y_val,
                mouse_x_val,
                canvas_size_val,
            ),
            move |_| {
                if let Some(canvas) = canvas_ref.cast::<HtmlCanvasElement>() {
                    let width = canvas.client_width() as f64;
                    let height = canvas.client_height() as f64;

                    // Get device pixel ratio for high-DPI support
                    let dpr = web_sys::window()
                        .map(|w| w.device_pixel_ratio())
                        .unwrap_or(1.0);

                    // Set canvas internal dimensions scaled by DPR
                    canvas.set_width((width * dpr) as u32);
                    canvas.set_height((height * dpr) as u32);

                    if let Some(ctx) = canvas.get_context("2d").ok().flatten() {
                        let ctx: CanvasRenderingContext2d = ctx.unchecked_into();

                        // Scale context so drawing coordinates remain in CSS pixels
                        ctx.scale(dpr, dpr).ok();

                        draw_timeline(
                            &ctx,
                            &rows,
                            width,
                            height,
                            row_height,
                            &hovered,
                            trace_start,
                            view_start_val,
                            view_end_val,
                            scroll_y_val,
                            mouse_x_val,
                        );
                    }
                }
                || ()
            },
        );
    }

    // Mouse wheel zoom (or vertical scroll with shift key)
    let onwheel = {
        let canvas_ref = canvas_ref.clone();
        let view_start = view_start.clone();
        let view_end = view_end.clone();
        let scroll_y = scroll_y.clone();
        let rows = rows.clone();
        let trace_start = trace.start_time;
        let trace_end = trace.end_time;
        Callback::from(move |e: WheelEvent| {
            e.prevent_default();

            if let Some(canvas) = canvas_ref.cast::<HtmlCanvasElement>() {
                // Shift+wheel = vertical scroll
                if e.shift_key() {
                    let height = canvas.client_height() as f64;
                    let content_height = 30.0 + 16.0 + rows.len() as f64 * row_height;
                    let max_scroll = (content_height - height).max(0.0);

                    let delta = e.delta_y();
                    let new_scroll = (*scroll_y + delta).clamp(0.0, max_scroll);
                    scroll_y.set(new_scroll);
                    return;
                }

                // Regular wheel = zoom
                let rect = canvas.get_bounding_client_rect();
                let mouse_x = e.client_x() as f64 - rect.left();
                let width = canvas.client_width() as f64;

                let vs = *view_start;
                let ve = *view_end;
                let view_duration = ve - vs;

                let mouse_frac = mouse_x / width;
                let mouse_time = vs as f64 + mouse_frac * view_duration as f64;

                let zoom_factor = if e.delta_y() > 0.0 { 1.03 } else { 1.0 / 1.03 };
                let new_duration = (view_duration as f64 * zoom_factor) as u64;

                let min_duration = 1000_u64;
                let max_duration = trace_end - trace_start;
                let new_duration = new_duration.clamp(min_duration, max_duration);

                let new_start = (mouse_time - mouse_frac * new_duration as f64) as i64;
                let new_end = new_start + new_duration as i64;

                let (final_start, final_end) = if new_start < trace_start as i64 {
                    (trace_start, trace_start + new_duration)
                } else if new_end > trace_end as i64 {
                    (trace_end.saturating_sub(new_duration), trace_end)
                } else {
                    (new_start as u64, new_end as u64)
                };

                view_start.set(final_start);
                view_end.set(final_end);
            }
        })
    };

    // Mouse down - start drag
    let onmousedown = {
        let canvas_ref = canvas_ref.clone();
        let is_dragging = is_dragging.clone();
        let drag_start_x = drag_start_x.clone();
        let drag_start_y = drag_start_y.clone();
        let drag_start_view = drag_start_view.clone();
        let drag_start_scroll_y = drag_start_scroll_y.clone();
        let view_start = view_start.clone();
        let view_end = view_end.clone();
        let scroll_y = scroll_y.clone();
        Callback::from(move |e: MouseEvent| {
            if e.button() == 0 {
                if let Some(canvas) = canvas_ref.cast::<HtmlCanvasElement>() {
                    let rect = canvas.get_bounding_client_rect();
                    let x = e.client_x() as f64 - rect.left();
                    let y = e.client_y() as f64 - rect.top();
                    is_dragging.set(true);
                    drag_start_x.set(x);
                    drag_start_y.set(y);
                    drag_start_view.set((*view_start, *view_end));
                    drag_start_scroll_y.set(*scroll_y);
                }
            }
        })
    };

    // Mouse move - hover detection and drag panning/scrolling
    let onmousemove = {
        let canvas_ref = canvas_ref.clone();
        let rows = rows.clone();
        let on_hover = on_hover.clone();
        let is_dragging = is_dragging.clone();
        let drag_start_x = drag_start_x.clone();
        let drag_start_y = drag_start_y.clone();
        let drag_start_view = drag_start_view.clone();
        let drag_start_scroll_y = drag_start_scroll_y.clone();
        let view_start = view_start.clone();
        let view_end = view_end.clone();
        let scroll_y = scroll_y.clone();
        let mouse_x = mouse_x.clone();
        let trace_start = trace.start_time;
        let trace_end = trace.end_time;
        Callback::from(move |e: MouseEvent| {
            if let Some(canvas) = canvas_ref.cast::<HtmlCanvasElement>() {
                let rect = canvas.get_bounding_client_rect();
                let x = e.client_x() as f64 - rect.left();
                let y = e.client_y() as f64 - rect.top();
                let width = canvas.client_width() as f64;
                let height = canvas.client_height() as f64;

                // Update mouse cursor position
                mouse_x.set(Some(x));

                if *is_dragging {
                    // Horizontal panning (time axis)
                    let (start_view_start, start_view_end) = *drag_start_view;
                    let view_duration = start_view_end - start_view_start;
                    let dx = x - *drag_start_x;

                    let time_delta = (dx / width) * view_duration as f64;
                    let new_start = (start_view_start as f64 - time_delta) as i64;
                    let new_end = new_start + view_duration as i64;

                    let (final_start, final_end) = if new_start < trace_start as i64 {
                        (trace_start, trace_start + view_duration)
                    } else if new_end > trace_end as i64 {
                        (trace_end.saturating_sub(view_duration), trace_end)
                    } else {
                        (new_start as u64, new_end as u64)
                    };

                    view_start.set(final_start);
                    view_end.set(final_end);

                    // Vertical scrolling
                    let dy = y - *drag_start_y;
                    let new_scroll_y = *drag_start_scroll_y - dy;

                    // Calculate max scroll based on content height
                    let content_height = 30.0 + 16.0 + rows.len() as f64 * row_height;
                    let max_scroll = (content_height - height).max(0.0);
                    let clamped_scroll_y = new_scroll_y.clamp(0.0, max_scroll);

                    scroll_y.set(clamped_scroll_y);
                } else {
                    let span_id = find_span_at(
                        &rows,
                        x,
                        y,
                        width,
                        row_height,
                        *view_start,
                        *view_end,
                        *scroll_y,
                    );
                    on_hover.emit(span_id);
                }
            }
        })
    };

    // Mouse up - end drag
    let onmouseup = {
        let canvas_ref = canvas_ref.clone();
        let rows = rows.clone();
        let view_start = view_start.clone();
        let view_end = view_end.clone();
        let scroll_y = scroll_y.clone();
        let on_hover = on_hover.clone();
        let mouse_x = mouse_x.clone();
        let is_dragging = is_dragging.clone();
        Callback::from(move |e: MouseEvent| {
            is_dragging.set(false);
            if let Some(canvas) = canvas_ref.cast::<HtmlCanvasElement>() {
                let rect = canvas.get_bounding_client_rect();
                let x = e.client_x() as f64 - rect.left();
                let y = e.client_y() as f64 - rect.top();
                let width = canvas.client_width() as f64;

                mouse_x.set(Some(x));
                let span_id = find_span_at(
                    &rows,
                    x,
                    y,
                    width,
                    row_height,
                    *view_start,
                    *view_end,
                    *scroll_y,
                );
                on_hover.emit(span_id);
            }
        })
    };

    // Click - select span (only if not dragging)
    let onclick = {
        let canvas_ref = canvas_ref.clone();
        let rows = rows.clone();
        let view_start = view_start.clone();
        let view_end = view_end.clone();
        let scroll_y = scroll_y.clone();
        let drag_start_x = drag_start_x.clone();
        let drag_start_y = drag_start_y.clone();
        Callback::from(move |e: MouseEvent| {
            if let Some(canvas) = canvas_ref.cast::<HtmlCanvasElement>() {
                let rect = canvas.get_bounding_client_rect();
                let x = e.client_x() as f64 - rect.left();
                let y = e.client_y() as f64 - rect.top();
                let width = canvas.client_width() as f64;

                // Check both horizontal and vertical drag distance
                let drag_distance_x = (x - *drag_start_x).abs();
                let drag_distance_y = (y - *drag_start_y).abs();
                if drag_distance_x < 5.0 && drag_distance_y < 5.0 {
                    if let Some(span_id) = find_span_at(
                        &rows,
                        x,
                        y,
                        width,
                        row_height,
                        *view_start,
                        *view_end,
                        *scroll_y,
                    ) {
                        let span = rows
                            .iter()
                            .flat_map(|r| r.iter())
                            .find(|s| s.span_id == span_id)
                            .cloned();
                        on_select.emit(span);
                    }
                }
            }
        })
    };

    let onmouseleave = {
        let on_hover = on_hover.clone();
        let is_dragging = is_dragging.clone();
        let mouse_x = mouse_x.clone();
        Callback::from(move |_: MouseEvent| {
            on_hover.emit(None);
            is_dragging.set(false);
            mouse_x.set(None);
        })
    };

    // Double-click to reset zoom and scroll
    let ondblclick = {
        let view_start = view_start.clone();
        let view_end = view_end.clone();
        let scroll_y = scroll_y.clone();
        let trace_start = trace.start_time;
        let trace_end = trace.end_time;
        Callback::from(move |_: MouseEvent| {
            view_start.set(trace_start);
            view_end.set(trace_end);
            scroll_y.set(0.0);
        })
    };

    let cursor_style = if *is_dragging {
        "cursor: grabbing"
    } else if hovered.is_some() {
        "cursor: pointer"
    } else {
        "cursor: grab"
    };

    // Calculate zoom percentage
    let total_duration = trace.end_time - trace.start_time;
    let view_duration = *view_end - *view_start;
    let zoom_percent = if view_duration > 0 {
        (total_duration as f64 / view_duration as f64 * 100.0).round() as u32
    } else {
        100
    };

    // Minimap position
    let minimap_left = if total_duration > 0 {
        (*view_start - trace.start_time) as f64 / total_duration as f64 * 100.0
    } else {
        0.0
    };
    let minimap_width = if total_duration > 0 {
        view_duration as f64 / total_duration as f64 * 100.0
    } else {
        100.0
    };

    // Zoom controls
    let on_zoom_in = {
        let view_start = view_start.clone();
        let view_end = view_end.clone();
        let trace_start = trace.start_time;
        Callback::from(move |_: MouseEvent| {
            let vs = *view_start;
            let ve = *view_end;
            let view_duration = ve - vs;
            let center = vs + view_duration / 2;
            let new_duration = (view_duration as f64 / 1.5) as u64;
            let new_duration = new_duration.max(1000);
            let new_start = center.saturating_sub(new_duration / 2).max(trace_start);
            view_start.set(new_start);
            view_end.set(new_start + new_duration);
        })
    };

    let on_zoom_out = {
        let view_start = view_start.clone();
        let view_end = view_end.clone();
        let trace_start = trace.start_time;
        let trace_end = trace.end_time;
        Callback::from(move |_: MouseEvent| {
            let vs = *view_start;
            let ve = *view_end;
            let view_duration = ve - vs;
            let center = vs + view_duration / 2;
            let new_duration = (view_duration as f64 * 1.5) as u64;
            let max_duration = trace_end - trace_start;
            let new_duration = new_duration.min(max_duration);
            let half = new_duration / 2;
            let new_start = if center < trace_start + half {
                trace_start
            } else if center > trace_end - half {
                trace_end.saturating_sub(new_duration)
            } else {
                center - half
            };
            view_start.set(new_start);
            view_end.set(new_start + new_duration);
        })
    };

    let on_reset_zoom = {
        let view_start = view_start.clone();
        let view_end = view_end.clone();
        let scroll_y = scroll_y.clone();
        let trace_start = trace.start_time;
        let trace_end = trace.end_time;
        Callback::from(move |_: MouseEvent| {
            view_start.set(trace_start);
            view_end.set(trace_end);
            scroll_y.set(0.0);
        })
    };

    html! {
        <div class="timeline-container">
            <canvas
                ref={canvas_ref}
                class="trace-canvas"
                style={cursor_style}
                {onwheel}
                {onmousedown}
                {onmousemove}
                {onmouseup}
                {onmouseleave}
                {onclick}
                {ondblclick}
            />
            <div class="timeline-controls">
                <div class="zoom-controls">
                    <button class="zoom-btn" onclick={on_zoom_out} title="Zoom out">{"−"}</button>
                    <span class="zoom-level">{format!("{}%", zoom_percent)}</span>
                    <button class="zoom-btn" onclick={on_zoom_in} title="Zoom in">{"+"}</button>
                    <button class="zoom-btn reset" onclick={on_reset_zoom} title="Reset zoom (double-click)">{"⟲"}</button>
                </div>
                <div class="minimap-track">
                    <div
                        class="minimap-viewport"
                        style={format!("left: {}%; width: {}%", minimap_left, minimap_width.max(2.0))}
                    />
                </div>
            </div>
        </div>
    }
}

/// Calculate a nice interval for time markers based on the visible duration.
/// Returns an interval that's a pure power of 10 (1ns, 10ns, 100ns, 1µs, 10µs, 100µs, 1ms, 10ms, 100ms, 1s, etc.)
fn calculate_nice_interval(view_duration: f64) -> u64 {
    // Aim for roughly 3-10 markers visible
    let target_markers = 5.0;
    let raw_interval = view_duration / target_markers;

    if raw_interval <= 0.0 {
        return 1_000_000; // Default to 1ms
    }

    // Round to nearest power of 10
    let log10 = raw_interval.log10();
    let power = log10.round();
    let interval = 10_f64.powf(power);

    // Ensure minimum interval of 1 nanosecond
    (interval as u64).max(1)
}

fn draw_timeline(
    ctx: &CanvasRenderingContext2d,
    rows: &[Vec<Span>],
    width: f64,
    height: f64,
    row_height: f64,
    hovered: &Option<String>,
    trace_start: u64,
    view_start: u64,
    view_end: u64,
    scroll_y: f64,
    mouse_x: Option<f64>,
) {
    // Top padding for the timeline
    let top_padding = 16.0;

    // Background
    ctx.set_fill_style_str(BG_PRIMARY);
    ctx.fill_rect(0.0, 0.0, width, height);

    let view_duration = (view_end - view_start) as f64;
    if view_duration <= 0.0 {
        return;
    }

    // Time axis with nice intervals (powers of 10)
    ctx.set_fill_style_str(TEXT_SECONDARY);
    ctx.set_font("11px monospace");

    // Calculate a nice interval based on view duration (aim for ~5-8 markers)
    let interval = calculate_nice_interval(view_duration);

    // Find the first marker time aligned to the interval (relative to trace start)
    let view_start_relative = view_start - trace_start;
    let first_marker_relative = ((view_start_relative / interval) + 1) * interval;

    // Draw markers at each interval
    let mut marker_time_relative = first_marker_relative;
    let view_end_relative = view_end - trace_start;

    while marker_time_relative <= view_end_relative {
        let marker_time_absolute = trace_start + marker_time_relative;
        let x = ((marker_time_absolute - view_start) as f64 / view_duration) * width;

        // Draw the time label (not affected by scroll)
        let time_label = format_time_label(marker_time_relative as f64);
        ctx.fill_text(&time_label, x + 4.0, top_padding + 12.0).ok();

        // Draw the vertical grid line
        ctx.set_stroke_style_str("#333333");
        ctx.begin_path();
        ctx.move_to(x, top_padding + 20.0);
        ctx.line_to(x, height);
        ctx.stroke();

        marker_time_relative += interval;
    }

    // The Y offset where spans begin (before scroll adjustment)
    let spans_y_start = top_padding + 30.0;

    // Draw spans with vertical scroll offset
    for (row_idx, row) in rows.iter().enumerate() {
        let y = spans_y_start + row_idx as f64 * row_height - scroll_y;

        // Skip rows that are completely above the visible area
        if y + row_height < spans_y_start {
            continue;
        }
        // Skip rows that are completely below the visible area
        if y > height {
            continue;
        }

        for span in row {
            let span_start_ns = span.start_time_unix_nano as f64;
            let span_end_ns = span.end_time_unix_nano as f64;

            if span_end_ns < view_start as f64 || span_start_ns > view_end as f64 {
                continue;
            }

            let visible_start = span_start_ns.max(view_start as f64);
            let visible_end = span_end_ns.min(view_end as f64);

            let x = ((visible_start - view_start as f64) / view_duration) * width;
            let w = ((visible_end - visible_start) / view_duration) * width;
            let w = w.max(2.0);

            let is_hovered = hovered.as_ref() == Some(&span.span_id);
            let base_color = service_color(&span.service_name);
            let color = match span.status {
                SpanStatus::Error => ERROR_COLOR,
                _ if is_hovered => &lighten_color(base_color),
                _ => base_color,
            };

            ctx.set_fill_style_str(color);
            ctx.fill_rect(x, y, w, row_height - 2.0);

            if w > 40.0 {
                ctx.set_fill_style_str("#000000");
                ctx.set_font("11px monospace");

                // Measure span name width
                let name_width = ctx
                    .measure_text(&span.name)
                    .map(|m| m.width())
                    .unwrap_or(0.0);
                let name_padding = 4.0;
                let name_end_x = name_width + name_padding * 2.0;

                // Measure duration label width
                let duration_ns = span.end_time_unix_nano - span.start_time_unix_nano;
                let duration_label = format_time_label(duration_ns as f64);
                ctx.set_font("9px monospace");
                let duration_width = ctx
                    .measure_text(&duration_label)
                    .map(|m| m.width())
                    .unwrap_or(0.0);
                let duration_x = w - duration_width - name_padding;

                // Check if both labels fit without overlapping (with some gap between them)
                let min_gap = 8.0;
                let show_duration = duration_x > name_end_x + min_gap;

                ctx.save();
                ctx.rect(x, y, w, row_height - 2.0);
                ctx.clip();

                // Draw span name
                ctx.set_font("11px monospace");
                ctx.fill_text(&span.name, x + name_padding, y + 15.0).ok();

                // Draw duration at trailing edge if it fits
                if show_duration {
                    ctx.set_font("9px monospace");
                    ctx.fill_text(&duration_label, x + duration_x, y + 15.0)
                        .ok();
                }

                ctx.restore();
            }
        }
    }

    // Draw header background over any spans that scrolled into the header area
    ctx.set_fill_style_str(BG_PRIMARY);
    ctx.fill_rect(0.0, 0.0, width, spans_y_start);

    // Redraw time axis labels on top (they were drawn first but may have been covered)
    ctx.set_fill_style_str(TEXT_SECONDARY);
    ctx.set_font("11px monospace");
    marker_time_relative = first_marker_relative;
    while marker_time_relative <= view_end_relative {
        let marker_time_absolute = trace_start + marker_time_relative;
        let x = ((marker_time_absolute - view_start) as f64 / view_duration) * width;
        let time_label = format_time_label(marker_time_relative as f64);
        ctx.fill_text(&time_label, x + 4.0, top_padding + 12.0).ok();
        marker_time_relative += interval;
    }

    // Draw mouse cursor vertical line and time label
    if let Some(mx) = mouse_x {
        // Calculate time at mouse position
        let mouse_frac = mx / width;
        let mouse_time = view_start as f64 + mouse_frac * view_duration;
        let time_relative = mouse_time - trace_start as f64;

        // Draw vertical line
        ctx.set_stroke_style_str("rgba(255, 255, 255, 0.5)");
        ctx.set_line_width(1.0);
        ctx.begin_path();
        ctx.move_to(mx, top_padding + 20.0);
        ctx.line_to(mx, height);
        ctx.stroke();

        // Draw time label with background
        let time_label = format_time_label(time_relative);
        ctx.set_font("11px monospace");

        // Measure text width for background
        let text_width = ctx
            .measure_text(&time_label)
            .map(|m| m.width())
            .unwrap_or(50.0);
        let padding = 4.0;
        let label_height = 16.0;

        // Position label - flip to left side if too close to right edge
        let label_x = if mx + text_width + padding * 2.0 + 4.0 > width {
            mx - text_width - padding * 2.0 - 4.0
        } else {
            mx + 4.0
        };

        // Draw background
        ctx.set_fill_style_str("#1a1a1a");
        ctx.fill_rect(
            label_x,
            top_padding + 2.0,
            text_width + padding * 2.0,
            label_height,
        );

        // Draw border
        ctx.set_stroke_style_str("#ffffff");
        ctx.set_line_width(1.0);
        ctx.stroke_rect(
            label_x,
            top_padding + 2.0,
            text_width + padding * 2.0,
            label_height,
        );

        // Draw text
        ctx.set_fill_style_str("#ffffff");
        ctx.fill_text(&time_label, label_x + padding, top_padding + 14.0)
            .ok();
    }
}
