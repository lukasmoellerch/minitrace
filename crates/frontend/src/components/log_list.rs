use shared::LogRecord;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlInputElement};
use yew::prelude::*;

use crate::utils::{format_relative_time, get_log_timestamp};

const ROW_HEIGHT: f64 = 36.0; // Height of each log row in pixels
const OVERSCAN: usize = 5; // Extra rows to render above/below visible area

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
    /// Total count of logs (may be more than logs.len() due to pagination)
    #[prop_or_default]
    pub total_count: usize,
    /// Whether there are more logs to load
    #[prop_or_default]
    pub has_more: bool,
    /// Callback to load more logs
    #[prop_or_default]
    pub on_load_more: Option<Callback<()>>,
    /// Whether currently loading more logs
    #[prop_or_default]
    pub loading_more: bool,
}

#[function_component(LogListView)]
pub fn log_list_view(props: &LogListProps) -> Html {
    let scroll_top = use_state(|| 0.0_f64);
    let container_height = use_state(|| 600.0_f64);
    let container_ref = use_node_ref();

    // Handle search input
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

    // Handle scroll events for virtualization
    let on_scroll = {
        let scroll_top = scroll_top.clone();
        let has_more = props.has_more;
        let on_load_more = props.on_load_more.clone();
        let loading_more = props.loading_more;
        let _logs_len = props.logs.len();

        Callback::from(move |e: Event| {
            if let Some(target) = e.target() {
                if let Ok(element) = target.dyn_into::<Element>() {
                    let new_scroll_top = element.scroll_top() as f64;
                    scroll_top.set(new_scroll_top);

                    // Check if we need to load more (near bottom)
                    if has_more && !loading_more {
                        let scroll_height = element.scroll_height() as f64;
                        let client_height = element.client_height() as f64;
                        let threshold = 200.0; // Load more when within 200px of bottom

                        if new_scroll_top + client_height >= scroll_height - threshold {
                            if let Some(ref callback) = on_load_more {
                                callback.emit(());
                            }
                        }
                    }
                }
            }
        })
    };

    // State to hold the ResizeObserver (kept alive for the component's lifetime)
    let observer_state = use_state(|| None::<web_sys::ResizeObserver>);
    let closure_state = use_state(|| None::<Closure<dyn FnMut(js_sys::Array)>>);

    // Set up ResizeObserver to track container height
    {
        let container_ref = container_ref.clone();
        let container_height = container_height.clone();
        let observer_state = observer_state.clone();
        let closure_state = closure_state.clone();

        use_effect_with(container_ref.clone(), move |container_ref| {
            if let Some(element) = container_ref.cast::<HtmlElement>() {
                // Set initial height
                container_height.set(element.client_height() as f64);

                // Create ResizeObserver
                let height_setter = container_height.clone();
                let closure = Closure::wrap(Box::new(move |entries: js_sys::Array| {
                    if let Some(entry) = entries.get(0).dyn_ref::<web_sys::ResizeObserverEntry>() {
                        let rect = entry.content_rect();
                        height_setter.set(rect.height());
                    }
                }) as Box<dyn FnMut(js_sys::Array)>);

                if let Ok(observer) = web_sys::ResizeObserver::new(closure.as_ref().unchecked_ref())
                {
                    observer.observe(&element);
                    observer_state.set(Some(observer));
                    closure_state.set(Some(closure));
                } else {
                    closure.forget();
                }
            }

            // Cleanup function
            let observer_state = observer_state.clone();
            let closure_state = closure_state.clone();
            move || {
                if let Some(observer) = (*observer_state).as_ref() {
                    observer.disconnect();
                }
                observer_state.set(None);
                closure_state.set(None);
            }
        });
    }

    // Calculate visible range
    let total_items = props.logs.len();
    let total_height = (total_items as f64) * ROW_HEIGHT;

    let visible_start = ((*scroll_top / ROW_HEIGHT).floor() as usize).saturating_sub(OVERSCAN);
    let visible_count =
        ((*container_height / ROW_HEIGHT).ceil() as usize) + (OVERSCAN * 2) + 1;
    let visible_end = (visible_start + visible_count).min(total_items);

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

    // Display count - use total_count if available, otherwise logs.len()
    let display_count = if props.total_count > 0 {
        props.total_count
    } else {
        props.logs.len()
    };

    let loaded_count = props.logs.len();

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
                <span class="log-count">
                    {if display_count == loaded_count {
                        format!("{} logs", display_count)
                    } else {
                        format!("{} / {} logs", loaded_count, display_count)
                    }}
                </span>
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
                <div class="log-table virtualized" ref={container_ref} onscroll={on_scroll}>
                    <div class="log-header">
                        <span class="col-severity">{"level"}</span>
                        <span class="col-service">{"service"}</span>
                        <span class="col-message">{"message"}</span>
                        <span class="col-trace">{"trace"}</span>
                        <span class="col-time">{"time"}</span>
                    </div>
                    <div class="log-table-inner virtualized-content" style={format!("height: {}px;", total_height)}>
                        {for (visible_start..visible_end).filter_map(|idx| {
                            props.logs.get(idx).map(|log| {
                                let log_clone = log.clone();
                                let on_select = props.on_select.clone();
                                let onclick = Callback::from(move |_| {
                                    on_select.emit(log_clone.clone());
                                });
                                let is_selected = props.selected_log_id.as_ref() == Some(&log.id);
                                let top = (idx as f64) * ROW_HEIGHT;
                                html! {
                                    <div
                                        class={classes!("log-row", "virtualized-row", severity_class(log), is_selected.then_some("selected"))}
                                        style={format!("top: {}px;", top)}
                                        {onclick}
                                    >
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
                            })
                        })}
                        {if props.loading_more {
                            html! {
                                <div class="loading-more" style={format!("top: {}px;", total_height)}>
                                    {"loading more..."}
                                </div>
                            }
                        } else {
                            html! {}
                        }}
                    </div>
                </div>
            }
        </div>
    }
}
