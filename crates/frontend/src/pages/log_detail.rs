use gloo_net::http::Request;
use shared::LogRecord;
use yew::prelude::*;
use yew_router::prelude::*;

use crate::components::Header;
use crate::constants::API_BASE;
use crate::routes::Route;
use crate::utils::format_timestamp;

#[derive(Properties, PartialEq)]
pub struct LogDetailProps {
    pub log_id: String,
}

#[function_component(LogDetailPage)]
pub fn log_detail_page(props: &LogDetailProps) -> Html {
    let log = use_state(|| None::<LogRecord>);
    let loading = use_state(|| true);
    let navigator = use_navigator().unwrap();

    {
        let log = log.clone();
        let loading = loading.clone();
        let log_id = props.log_id.clone();
        use_effect_with(log_id.clone(), move |_| {
            wasm_bindgen_futures::spawn_local(async move {
                let url = format!("{}/logs/{}", API_BASE, log_id);
                if let Ok(resp) = Request::get(&url).send().await {
                    if let Ok(fetched) = resp.json::<LogRecord>().await {
                        log.set(Some(fetched));
                    }
                }
                loading.set(false);
            });
            || ()
        });
    }

    let on_back = {
        let navigator = navigator.clone();
        Callback::from(move |_: MouseEvent| {
            navigator.push(&Route::Logs);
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

    html! {
        <>
            <Header />
            <main class="main">
                <div class="log-detail-view">
                    if *loading {
                        <div class="empty">{"loading..."}</div>
                    } else if let Some(log_record) = (*log).as_ref() {
                        <div class="log-detail-header">
                            <button class="back-btn" onclick={on_back}>{"← back to logs"}</button>
                            <span class={classes!("log-severity-badge", severity_class(log_record))}>
                                {&log_record.severity_text}
                            </span>
                            <span class="log-service">{&log_record.service_name}</span>
                            <span class="log-timestamp">{format_timestamp(log_record.timestamp_unix_nano)}</span>
                        </div>

                        <div class="log-detail-body">
                            <h3>{"Message"}</h3>
                            <pre class="log-body-text">{&log_record.body}</pre>
                        </div>

                        <div class="log-detail-section">
                            <h3>{"Details"}</h3>
                            <div class="log-detail-grid">
                                <div class="log-detail-item">
                                    <span class="label">{"Log ID"}</span>
                                    <span class="value mono">{&log_record.id}</span>
                                </div>
                                <div class="log-detail-item">
                                    <span class="label">{"Service"}</span>
                                    <span class="value">{&log_record.service_name}</span>
                                </div>
                                <div class="log-detail-item">
                                    <span class="label">{"Severity"}</span>
                                    <span class="value">{format!("{} ({})", log_record.severity_text, log_record.severity as i32)}</span>
                                </div>
                                <div class="log-detail-item">
                                    <span class="label">{"Timestamp"}</span>
                                    <span class="value mono">{format_timestamp(log_record.timestamp_unix_nano)}</span>
                                </div>
                                if let Some(trace_id) = &log_record.trace_id {
                                    <div class="log-detail-item">
                                        <span class="label">{"Trace ID"}</span>
                                        <Link<Route> to={Route::TraceDetail { trace_id: trace_id.clone() }} classes="value mono link">
                                            {trace_id}
                                        </Link<Route>>
                                    </div>
                                }
                                if let Some(span_id) = &log_record.span_id {
                                    <div class="log-detail-item">
                                        <span class="label">{"Span ID"}</span>
                                        <span class="value mono">{span_id}</span>
                                    </div>
                                }
                            </div>
                        </div>

                        if !log_record.attributes.is_empty() {
                            <div class="log-detail-section">
                                <h3>{"Attributes"}</h3>
                                <div class="attributes-table">
                                    {for log_record.attributes.iter().map(|attr| html! {
                                        <div class="attribute-row">
                                            <span class="attribute-key">{&attr.key}</span>
                                            <span class="attribute-value">{&attr.value}</span>
                                        </div>
                                    })}
                                </div>
                            </div>
                        }

                        if !log_record.resource_attributes.is_empty() {
                            <div class="log-detail-section">
                                <h3>{"Resource Attributes"}</h3>
                                <div class="attributes-table">
                                    {for log_record.resource_attributes.iter().map(|attr| html! {
                                        <div class="attribute-row">
                                            <span class="attribute-key">{&attr.key}</span>
                                            <span class="attribute-value">{&attr.value}</span>
                                        </div>
                                    })}
                                </div>
                            </div>
                        }
                    } else {
                        <div class="empty">{"log not found"}</div>
                    }
                </div>
            </main>
        </>
    }
}
