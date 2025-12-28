use yew::prelude::*;
use yew_router::prelude::*;

use crate::routes::Route;

#[function_component(HomePage)]
pub fn home_page() -> Html {
    html! {
        <div class="home-page">
            <div class="home-content">
                <h1 class="home-title">{"minitrace"}</h1>
                <p class="home-subtitle">{"A minimal OpenTelemetry trace & log viewer"}</p>
                <div class="home-actions">
                    <Link<Route> to={Route::Traces} classes="home-btn primary">
                        {"View Traces"}
                    </Link<Route>>
                    <Link<Route> to={Route::Logs} classes="home-btn secondary">
                        {"View Logs"}
                    </Link<Route>>
                </div>
                <div class="home-info">
                    <h3>{"OTLP Endpoints"}</h3>
                    <p>{"Traces: "}<code>{"http://127.0.0.1:3000/v1/traces"}</code></p>
                    <p>{"Logs: "}<code>{"http://127.0.0.1:3000/v1/logs"}</code></p>
                    <h3>{"Search Operators"}</h3>
                    <p class="search-help">
                        {"Use operators like "}
                        <code>{"service:api"}</code>{", "}
                        <code>{"level:error"}</code>{", "}
                        <code>{"trace:abc123"}</code>{", "}
                        <code>{"status:error"}</code>{", "}
                        <code>{"duration:>100"}</code>{", "}
                        <code>{"attr.key:value"}</code>
                    </p>
                </div>
            </div>
        </div>
    }
}
