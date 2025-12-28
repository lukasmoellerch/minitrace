use yew::prelude::*;
use yew_router::prelude::*;

use crate::pages::{HomePage, LogDetailPage, LogsPage, TraceDetailPage, TracesPage};

#[derive(Clone, Routable, PartialEq)]
pub enum Route {
    #[at("/")]
    Home,
    #[at("/traces")]
    Traces,
    #[at("/traces/:trace_id")]
    TraceDetail { trace_id: String },
    #[at("/logs")]
    Logs,
    #[at("/logs/:log_id")]
    LogDetail { log_id: String },
    #[not_found]
    #[at("/404")]
    NotFound,
}

pub fn switch(routes: Route) -> Html {
    match routes {
        Route::Home => html! { <HomePage /> },
        Route::Traces => html! { <TracesPage /> },
        Route::TraceDetail { trace_id } => html! { <TraceDetailPage {trace_id} /> },
        Route::Logs => html! { <LogsPage /> },
        Route::LogDetail { log_id } => html! { <LogDetailPage {log_id} /> },
        Route::NotFound => html! {
            <div class="not-found">
                <h1>{"404"}</h1>
                <p>{"Page not found"}</p>
                <Link<Route> to={Route::Home}>{"Go home"}</Link<Route>>
            </div>
        },
    }
}
