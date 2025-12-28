use shared::LogRecord;
use yew::prelude::*;
use yew_router::prelude::*;

use crate::routes::Route;
use crate::utils::{format_timestamp, get_log_timestamp};

#[derive(Properties, PartialEq)]
pub struct LogDetailPanelProps {
    pub log: LogRecord,
    pub on_close: Callback<MouseEvent>,
}

#[function_component(LogDetailPanel)]
pub fn log_detail_panel(props: &LogDetailPanelProps) -> Html {
    let log = &props.log;

    let severity_class = match log.severity.as_str() {
        "FATAL" => "severity-fatal",
        "ERROR" => "severity-error",
        "WARN" => "severity-warn",
        "INFO" => "severity-info",
        "DEBUG" => "severity-debug",
        "TRACE" => "severity-trace",
        _ => "severity-unspecified",
    };

    let timestamp = get_log_timestamp(log.timestamp_unix_nano, log.observed_timestamp_unix_nano);

    html! {
        <div class="log-detail-panel">
            <div class="panel-header">
                <span class={classes!("log-severity-badge", severity_class)}>
                    {&log.severity_text}
                </span>
                <span class="panel-title">{&log.service_name}</span>
                <button onclick={props.on_close.clone()}>{"×"}</button>
            </div>
            <div class="panel-body">
                // Message
                <div class="attr-group">
                    <div class="group-header">{"message"}</div>
                    <div class="group-content">
                        <pre class="log-message-body">{&log.body}</pre>
                    </div>
                </div>

                // Details
                <div class="attr-group">
                    <div class="group-header">{"details"}</div>
                    <div class="group-content">
                        <div class="detail-row">
                            <span class="label">{"timestamp"}</span>
                            <span class="value mono">{format_timestamp(timestamp)}</span>
                        </div>
                        <div class="detail-row">
                            <span class="label">{"severity"}</span>
                            <span class={classes!("value", severity_class)}>
                                {format!("{} ({})", log.severity_text, log.severity as i32)}
                            </span>
                        </div>
                        if let Some(ref trace_id) = log.trace_id {
                            <div class="detail-row">
                                <span class="label">{"trace"}</span>
                                <Link<Route> to={Route::TraceDetail { trace_id: trace_id.clone() }} classes="value mono link">
                                    {trace_id}
                                </Link<Route>>
                            </div>
                        }
                        if let Some(ref span_id) = log.span_id {
                            <div class="detail-row">
                                <span class="label">{"span"}</span>
                                <span class="value mono">{span_id}</span>
                            </div>
                        }
                    </div>
                </div>

                // Attributes
                if !log.attributes.is_empty() {
                    <div class="attr-group">
                        <div class="group-header">{"attributes"}</div>
                        <div class="group-content">
                            {for log.attributes.iter().map(|attr| html! {
                                <div class="detail-row">
                                    <span class="label">{&attr.key}</span>
                                    <span class="value">{&attr.value}</span>
                                </div>
                            })}
                        </div>
                    </div>
                }

                // Resource Attributes
                if !log.resource_attributes.is_empty() {
                    <div class="attr-group">
                        <div class="group-header">{"resource"}</div>
                        <div class="group-content">
                            {for log.resource_attributes.iter().map(|attr| html! {
                                <div class="detail-row">
                                    <span class="label">{&attr.key}</span>
                                    <span class="value">{&attr.value}</span>
                                </div>
                            })}
                        </div>
                    </div>
                }
            </div>
        </div>
    }
}
