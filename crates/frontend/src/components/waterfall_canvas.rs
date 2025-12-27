use shared::{Span, SpanStatus, Trace};
use std::collections::HashSet;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, KeyboardEvent, MouseEvent, ResizeObserver};
use yew::prelude::*;

use crate::constants::{
    lighten_color, service_color, BG_FOCUS, BG_HOVER, BG_PRIMARY, BG_SECONDARY, ERROR_COLOR,
    FOCUS_RING_COLOR, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::utils::{
    build_waterfall_spans, compute_has_children, filter_collapsed_spans, format_duration,
};

#[derive(Properties, PartialEq)]
pub struct WaterfallCanvasProps {
    pub trace: Trace,
    pub hovered_span: Option<String>,
    pub on_hover: Callback<Option<String>>,
    pub on_select: Callback<Option<Span>>,
}

#[function_component(WaterfallCanvas)]
pub fn waterfall_canvas(props: &WaterfallCanvasProps) -> Html {
    let canvas_ref = use_node_ref();
    let trace = props.trace.clone();
    let hovered = props.hovered_span.clone();
    let on_hover = props.on_hover.clone();
    let on_select = props.on_select.clone();
    let collapsed_spans = use_state(HashSet::<String>::new);

    // Keyboard navigation: track focused row index
    let focused_index = use_state(|| Option::<usize>::None);

    // Canvas size state - updated by ResizeObserver to trigger re-renders
    let canvas_size = use_state(|| (0.0_f64, 0.0_f64));

    // Set up ResizeObserver to re-render on resize
    {
        let canvas_ref = canvas_ref.clone();
        let canvas_size = canvas_size.clone();
        use_effect_with(canvas_ref.clone(), move |_| {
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
                    std::mem::forget(cb);
                    std::mem::forget(obs);
                }
            }

            || ()
        });
    }

    // Build full span tree and filter based on collapsed state
    let all_spans = build_waterfall_spans(&trace.spans);
    let has_children = compute_has_children(&all_spans);
    let sorted_spans = filter_collapsed_spans(&all_spans, &collapsed_spans);

    // Clamp focused_index if it's out of bounds after collapse
    {
        let focused_index = focused_index.clone();
        let span_count = sorted_spans.len();
        use_effect_with(span_count, move |&count| {
            if let Some(idx) = *focused_index {
                if count > 0 && idx >= count {
                    focused_index.set(Some(count - 1));
                } else if count == 0 {
                    focused_index.set(None);
                }
            }
            || ()
        });
    }

    let row_height = 28.0;
    let canvas_height = (sorted_spans.len() as f64 * row_height + 40.0).max(200.0);
    let label_width = 300.0;
    let toggle_width = 20.0;

    {
        let canvas_ref = canvas_ref.clone();
        let trace = trace.clone();
        let hovered = hovered.clone();
        let sorted_spans = sorted_spans.clone();
        let collapsed_spans = collapsed_spans.clone();
        let has_children = has_children.clone();
        let canvas_size_val = *canvas_size;
        let focused_index_val = *focused_index;
        use_effect_with(
            (
                trace.trace_id.clone(),
                hovered.clone(),
                (*collapsed_spans).clone(),
                canvas_size_val,
                focused_index_val,
            ),
            move |_| {
                if let Some(canvas) = canvas_ref.cast::<HtmlCanvasElement>() {
                    let width = canvas.client_width() as f64;

                    // Get device pixel ratio for high-DPI support
                    let dpr = web_sys::window()
                        .map(|w| w.device_pixel_ratio())
                        .unwrap_or(1.0);

                    // Set canvas internal dimensions scaled by DPR
                    canvas.set_width((width * dpr) as u32);
                    canvas.set_height((canvas_height * dpr) as u32);

                    if let Some(ctx) = canvas.get_context("2d").ok().flatten() {
                        let ctx: CanvasRenderingContext2d = ctx.unchecked_into();

                        // Scale context so drawing coordinates remain in CSS pixels
                        ctx.scale(dpr, dpr).ok();

                        draw_waterfall(
                            &ctx,
                            &sorted_spans,
                            width,
                            canvas_height,
                            row_height,
                            label_width,
                            toggle_width,
                            &hovered,
                            focused_index_val,
                            trace.start_time,
                            trace.end_time,
                            &collapsed_spans,
                            &has_children,
                        );
                    }
                }
                || ()
            },
        );
    }

    let onmousemove = {
        let canvas_ref = canvas_ref.clone();
        let sorted_spans = sorted_spans.clone();
        let on_hover = on_hover.clone();
        Callback::from(move |e: MouseEvent| {
            if let Some(canvas) = canvas_ref.cast::<HtmlCanvasElement>() {
                let rect = canvas.get_bounding_client_rect();
                let y = e.client_y() as f64 - rect.top();
                let row = ((y - 30.0) / row_height).floor() as usize;
                if row < sorted_spans.len() {
                    on_hover.emit(Some(sorted_spans[row].0.span_id.clone()));
                } else {
                    on_hover.emit(None);
                }
            }
        })
    };

    let onclick = {
        let canvas_ref = canvas_ref.clone();
        let sorted_spans = sorted_spans.clone();
        let collapsed_spans = collapsed_spans.clone();
        let has_children = has_children.clone();
        let on_select = on_select.clone();
        let focused_index = focused_index.clone();
        Callback::from(move |e: MouseEvent| {
            if let Some(canvas) = canvas_ref.cast::<HtmlCanvasElement>() {
                let rect = canvas.get_bounding_client_rect();
                let x = e.client_x() as f64 - rect.left();
                let y = e.client_y() as f64 - rect.top();
                let row = ((y - 30.0) / row_height).floor() as usize;
                if row < sorted_spans.len() {
                    let (span, depth) = &sorted_spans[row];
                    let toggle_x = 8.0 + (*depth as f64) * 12.0;

                    // Update focused index to clicked row for keyboard nav continuity
                    focused_index.set(Some(row));

                    if x >= toggle_x
                        && x <= toggle_x + toggle_width
                        && has_children.contains(&span.span_id)
                    {
                        let mut new_collapsed = (*collapsed_spans).clone();
                        if new_collapsed.contains(&span.span_id) {
                            new_collapsed.remove(&span.span_id);
                        } else {
                            new_collapsed.insert(span.span_id.clone());
                        }
                        collapsed_spans.set(new_collapsed);
                    } else {
                        on_select.emit(Some(span.clone()));
                    }
                }
            }
        })
    };

    let onmouseleave = { Callback::from(move |_: MouseEvent| on_hover.emit(None)) };

    // Keyboard navigation handler
    let onkeydown = {
        let sorted_spans = sorted_spans.clone();
        let collapsed_spans = collapsed_spans.clone();
        let has_children = has_children.clone();
        let focused_index = focused_index.clone();
        let on_select = on_select.clone();
        Callback::from(move |e: KeyboardEvent| {
            let key = e.key();
            let span_count = sorted_spans.len();
            if span_count == 0 {
                return;
            }

            match key.as_str() {
                "ArrowDown" => {
                    e.prevent_default();
                    let new_idx = match *focused_index {
                        Some(idx) => (idx + 1).min(span_count - 1),
                        None => 0,
                    };
                    focused_index.set(Some(new_idx));
                }
                "ArrowUp" => {
                    e.prevent_default();
                    let new_idx = match *focused_index {
                        Some(idx) => idx.saturating_sub(1),
                        None => 0,
                    };
                    focused_index.set(Some(new_idx));
                }
                "ArrowRight" => {
                    e.prevent_default();
                    if let Some(idx) = *focused_index {
                        if idx < sorted_spans.len() {
                            let (span, _) = &sorted_spans[idx];
                            let span_id = &span.span_id;

                            if has_children.contains(span_id) {
                                // If collapsed, expand it
                                if collapsed_spans.contains(span_id) {
                                    let mut new_collapsed = (*collapsed_spans).clone();
                                    new_collapsed.remove(span_id);
                                    collapsed_spans.set(new_collapsed);
                                } else {
                                    // Already expanded, move to first child (next row)
                                    let new_idx = (idx + 1).min(span_count - 1);
                                    focused_index.set(Some(new_idx));
                                }
                            }
                        }
                    }
                }
                "ArrowLeft" => {
                    e.prevent_default();
                    if let Some(idx) = *focused_index {
                        if idx < sorted_spans.len() {
                            let (span, _) = &sorted_spans[idx];
                            let span_id = &span.span_id;

                            // If has children and is expanded, collapse it
                            if has_children.contains(span_id) && !collapsed_spans.contains(span_id)
                            {
                                let mut new_collapsed = (*collapsed_spans).clone();
                                new_collapsed.insert(span_id.clone());
                                collapsed_spans.set(new_collapsed);
                            } else if let Some(parent_id) = &span.parent_span_id {
                                // Move to parent span
                                if let Some(parent_idx) = sorted_spans
                                    .iter()
                                    .position(|(s, _)| &s.span_id == parent_id)
                                {
                                    focused_index.set(Some(parent_idx));
                                }
                            }
                        }
                    }
                }
                "Enter" | " " => {
                    e.prevent_default();
                    if let Some(idx) = *focused_index {
                        if idx < sorted_spans.len() {
                            let (span, _) = &sorted_spans[idx];
                            on_select.emit(Some(span.clone()));
                        }
                    }
                }
                "Escape" => {
                    // Clear focus
                    focused_index.set(None);
                }
                _ => {}
            }
        })
    };

    // Focus canvas on click to enable keyboard navigation
    let onfocus = {
        let focused_index = focused_index.clone();
        let sorted_spans = sorted_spans.clone();
        Callback::from(move |_: FocusEvent| {
            // If nothing focused yet, focus first span
            if focused_index.is_none() && !sorted_spans.is_empty() {
                focused_index.set(Some(0));
            }
        })
    };

    html! {
        <canvas
            ref={canvas_ref}
            class="trace-canvas"
            style={format!("height: {}px", canvas_height)}
            tabindex="0"
            {onmousemove}
            {onmouseleave}
            {onclick}
            {onkeydown}
            {onfocus}
        />
    }
}

fn draw_waterfall(
    ctx: &CanvasRenderingContext2d,
    spans: &[(Span, usize)],
    width: f64,
    height: f64,
    row_height: f64,
    label_width: f64,
    toggle_width: f64,
    hovered: &Option<String>,
    focused_index: Option<usize>,
    trace_start: u64,
    trace_end: u64,
    collapsed: &HashSet<String>,
    has_children: &HashSet<String>,
) {
    // Background
    ctx.set_fill_style_str(BG_PRIMARY);
    ctx.fill_rect(0.0, 0.0, width, height);

    let duration = (trace_end - trace_start) as f64;
    if duration <= 0.0 {
        return;
    }

    let bar_area_width = width - label_width;

    // Header
    ctx.set_fill_style_str(BG_SECONDARY);
    ctx.fill_rect(0.0, 0.0, width, 28.0);
    ctx.set_fill_style_str(TEXT_SECONDARY);
    ctx.set_font("11px monospace");
    ctx.fill_text("operation", 8.0, 18.0).ok();

    // Time axis in header
    let time_labels = 4;
    for i in 0..=time_labels {
        let x = label_width + (i as f64 / time_labels as f64) * bar_area_width;
        let time_ms = (i as f64 / time_labels as f64) * duration / 1_000_000.0;
        ctx.fill_text(&format!("{:.1}ms", time_ms), x + 4.0, 18.0)
            .ok();
    }

    // Draw spans
    for (idx, (span, depth)) in spans.iter().enumerate() {
        let y = 30.0 + idx as f64 * row_height;
        let is_hovered = hovered.as_ref() == Some(&span.span_id);
        let is_focused = focused_index == Some(idx);
        let is_collapsed = collapsed.contains(&span.span_id);
        let span_has_children = has_children.contains(&span.span_id);

        // Row background
        if is_focused {
            ctx.set_fill_style_str(BG_FOCUS);
            ctx.fill_rect(0.0, y, width, row_height);
            // Draw focus indicator (left border)
            ctx.set_fill_style_str(FOCUS_RING_COLOR);
            ctx.fill_rect(0.0, y, 3.0, row_height);
        } else if is_hovered {
            ctx.set_fill_style_str(BG_HOVER);
            ctx.fill_rect(0.0, y, width, row_height);
        }

        let indent = *depth as f64 * 12.0;
        let toggle_x = 8.0 + indent;

        // Draw collapse/expand toggle for spans with children
        if span_has_children {
            ctx.set_fill_style_str(TEXT_SECONDARY);
            ctx.set_font("12px monospace");
            let toggle_char = if is_collapsed { "▶" } else { "▼" };
            ctx.fill_text(toggle_char, toggle_x, y + 18.0).ok();
        }

        // Span name
        ctx.set_fill_style_str(if is_hovered || is_focused {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        });
        ctx.set_font("12px monospace");
        let name_x = toggle_x + toggle_width;
        ctx.save();
        ctx.rect(0.0, y, label_width - 8.0, row_height);
        ctx.clip();
        ctx.fill_text(&span.name, name_x, y + 18.0).ok();
        ctx.restore();

        // Duration bar
        let span_start = (span.start_time_unix_nano - trace_start) as f64;
        let span_duration = (span.end_time_unix_nano - span.start_time_unix_nano) as f64;

        let x = label_width + (span_start / duration) * bar_area_width;
        let w = (span_duration / duration) * bar_area_width;
        let w = w.max(2.0);

        let base_color = service_color(&span.service_name);
        let color = match span.status {
            SpanStatus::Error => ERROR_COLOR.to_string(),
            _ if is_hovered || is_focused => lighten_color(base_color),
            _ => base_color.to_string(),
        };

        ctx.set_fill_style_str(&color);
        ctx.fill_rect(x, y + 6.0, w, row_height - 12.0);

        // Duration label
        let dur_ms = span_duration / 1_000_000.0;
        ctx.set_fill_style_str(TEXT_SECONDARY);
        ctx.set_font("10px monospace");
        ctx.fill_text(&format_duration(dur_ms), x + w + 4.0, y + 16.0)
            .ok();

        // Row separator
        ctx.set_stroke_style_str("#2a2a2a");
        ctx.begin_path();
        ctx.move_to(0.0, y + row_height);
        ctx.line_to(width, y + row_height);
        ctx.stroke();
    }
}
