use shared::Trace;
use wasm_bindgen::JsCast;
use web_sys::HtmlInputElement;
use yew::prelude::*;
use yew_router::prelude::*;

use crate::routes::Route;
use crate::utils::{format_duration, format_relative_time};

#[derive(Properties, PartialEq)]
pub struct TraceListProps {
    pub traces: Vec<Trace>,
    pub loading: bool,
    pub auto_refresh: bool,
    pub on_clear: Callback<MouseEvent>,
    pub on_toggle_auto_refresh: Callback<MouseEvent>,
    pub search_query: String,
    pub on_search_input: Callback<String>,
}

#[function_component(TraceListView)]
pub fn trace_list_view(props: &TraceListProps) -> Html {
    let navigator = use_navigator().unwrap();

    let on_input = {
        let on_search_input = props.on_search_input.clone();
        Callback::from(move |e: InputEvent| {
            if let Some(input) = e
                .target()
                .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
            {
                on_search_input.emit(input.value());
            }
        })
    };

    html! {
        <div class="trace-list-view">
            <div class="toolbar">
                <input
                    type="text"
                    class="search-input"
                    placeholder="Search..."
                    value={props.search_query.clone()}
                    oninput={on_input}
                />
                <span class="trace-count">{format!("{} traces", props.traces.len())}</span>
                <button
                    class={classes!(props.auto_refresh.then_some("active"))}
                    onclick={props.on_toggle_auto_refresh.clone()}
                >
                    {if props.auto_refresh { "● live" } else { "○ paused" }}
                </button>
                <button onclick={props.on_clear.clone()}>{"clear"}</button>
            </div>

            if props.loading {
                <div class="empty">{"loading..."}</div>
            } else if props.traces.is_empty() {
                <div class="empty">
                    if props.search_query.is_empty() {
                        <div>{"no traces"}</div>
                        <div class="hint">{"send traces to http://127.0.0.1:3000/v1/traces"}</div>
                    } else {
                        <div>{"no matching traces"}</div>
                        <div class="hint">{format!("no traces match \"{}\"", props.search_query)}</div>
                    }
                </div>
            } else {
                <div class="trace-table">
                    <div class="trace-table-inner">
                        <div class="trace-header">
                            <span class="col-service">{"service"}</span>
                            <span class="col-operation">{"operation"}</span>
                            <span class="col-trace-id">{"trace id"}</span>
                            <span class="col-spans">{"spans"}</span>
                            <span class="col-duration">{"duration"}</span>
                            <span class="col-time">{"received"}</span>
                        </div>
                        {for props.traces.iter().map(|trace| {
                            let trace_id = trace.trace_id.clone();
                            let navigator = navigator.clone();
                            let onclick = Callback::from(move |_| {
                                navigator.push(&Route::TraceDetail { trace_id: trace_id.clone() });
                            });
                            html! {
                                <div class="trace-row" {onclick}>
                                    <span class="col-service">{&trace.service_name}</span>
                                    <span class="col-operation">{&trace.root_span_name}</span>
                                    <span class="col-trace-id">{&trace.trace_id[..16]}</span>
                                    <span class="col-spans">{trace.span_count}</span>
                                    <span class="col-duration">{format_duration(trace.duration_ms)}</span>
                                    <span class="col-time">{format_relative_time(trace.start_time)}</span>
                                </div>
                            }
                        })}
                    </div>
                </div>
            }
        </div>
    }
}
