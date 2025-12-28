use shared::LogRecord;
use wasm_bindgen::JsCast;
use web_sys::HtmlInputElement;
use yew::prelude::*;

use crate::utils::{format_relative_time, get_log_timestamp};

#[derive(Properties, PartialEq)]
pub struct LogListProps {
    pub logs: Vec<LogRecord>,
    pub loading: bool,
    pub auto_refresh: bool,
    pub on_clear: Callback<MouseEvent>,
    pub on_toggle_auto_refresh: Callback<MouseEvent>,
    pub search_query: String,
    pub on_search_input: Callback<String>,
    pub on_select: Callback<LogRecord>,
    #[prop_or_default]
    pub selected_log_id: Option<String>,
}

#[function_component(LogListView)]
pub fn log_list_view(props: &LogListProps) -> Html {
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

    let severity_class = |log: &LogRecord| -> &'static str {
        match log.severity.as_str() {
            "FATAL" => "severity-fatal",
            "ERROR" => "severity-error",
            "WARN" => "severity-warn",
            "INFO" => "severity-info",
            "DEBUG" => "severity-debug",
            "TRACE" => "severity-trace",
            _ => "severity-unspecified",
        }
    };

    let truncate_body = |body: &str, max_len: usize| -> String {
        if body.len() <= max_len {
            body.to_string()
        } else {
            format!("{}...", &body[..max_len])
        }
    };

    html! {
        <div class="log-list-view">
            <div class="toolbar">
                <input
                    type="text"
                    class="search-input"
                    placeholder="Search... (try service:api level:error)"
                    value={props.search_query.clone()}
                    oninput={on_input}
                />
                <span class="log-count">{format!("{} logs", props.logs.len())}</span>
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
            } else if props.logs.is_empty() {
                <div class="empty">
                    if props.search_query.is_empty() {
                        <div>{"no logs"}</div>
                        <div class="hint">{"send logs to http://127.0.0.1:3000/v1/logs"}</div>
                    } else {
                        <div>{"no matching logs"}</div>
                        <div class="hint">{format!("no logs match \"{}\"", props.search_query)}</div>
                    }
                </div>
            } else {
                <div class="log-table">
                    <div class="log-table-inner">
                        <div class="log-header">
                            <span class="col-severity">{"level"}</span>
                            <span class="col-service">{"service"}</span>
                            <span class="col-message">{"message"}</span>
                            <span class="col-trace">{"trace"}</span>
                            <span class="col-time">{"time"}</span>
                        </div>
                        {for props.logs.iter().map(|log| {
                            let log_clone = log.clone();
                            let on_select = props.on_select.clone();
                            let onclick = Callback::from(move |_| {
                                on_select.emit(log_clone.clone());
                            });
                            let is_selected = props.selected_log_id.as_ref() == Some(&log.id);
                            html! {
                                <div class={classes!("log-row", severity_class(log), is_selected.then_some("selected"))} {onclick}>
                                    <span class={classes!("col-severity", severity_class(log))}>
                                        {&log.severity_text}
                                    </span>
                                    <span class="col-service">{&log.service_name}</span>
                                    <span class="col-message">{truncate_body(&log.body, 100)}</span>
                                    <span class="col-trace">
                                        {if let Some(ref trace_id) = log.trace_id {
                                            html! { <span class="trace-link">{&trace_id[..8.min(trace_id.len())]}</span> }
                                        } else {
                                            html! { <span class="no-trace">{"-"}</span> }
                                        }}
                                    </span>
                                    <span class="col-time">{format_relative_time(get_log_timestamp(log.timestamp_unix_nano, log.observed_timestamp_unix_nano))}</span>
                                </div>
                            }
                        })}
                    </div>
                </div>
            }
        </div>
    }
}
