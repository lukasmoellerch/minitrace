use yew::prelude::*;
use yew_router::prelude::*;

use crate::routes::Route;

#[function_component(HomePage)]
pub fn home_page() -> Html {
    html! {
        <div class="home-page">
            <div class="home-content">
                <h1 class="home-title">{"minitrace"}</h1>
                <p class="home-subtitle">{"A minimal OpenTelemetry trace viewer"}</p>
                <div class="home-actions">
                    <Link<Route> to={Route::Traces} classes="home-btn primary">
                        {"View Traces"}
                    </Link<Route>>
                </div>
                <div class="home-info">
                    <p>{"Send traces to "}<code>{"http://127.0.0.1:3000/v1/traces"}</code></p>
                </div>
            </div>
        </div>
    }
}
