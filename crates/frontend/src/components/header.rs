use shared::Trace;
use yew::prelude::*;
use yew_router::prelude::*;

use crate::routes::Route;
use crate::utils::format_duration;

#[derive(Properties, PartialEq)]
pub struct HeaderProps {
    #[prop_or_default]
    pub trace: Option<Trace>,
}

#[function_component(Header)]
pub fn header(props: &HeaderProps) -> Html {
    let navigator = use_navigator().unwrap();

    let on_back = {
        let navigator = navigator.clone();
        Callback::from(move |_: MouseEvent| {
            navigator.push(&Route::Traces);
        })
    };

    html! {
        <header class="header">
            {if let Some(trace) = &props.trace {
                html! {
                    <>
                        <button class="back-btn" onclick={on_back}>{"←"}</button>
                        <span class="header-trace-name">{&trace.root_span_name}</span>
                        <span class="sep">{"|"}</span>
                        <span class="header-trace-meta">
                            {format!("{} · {} spans · {}",
                                trace.service_name,
                                trace.span_count,
                                format_duration(trace.duration_ms)
                            )}
                        </span>
                    </>
                }
            } else {
                html! {
                    <>
                        <Link<Route> to={Route::Home} classes="logo">{"minitrace"}</Link<Route>>
                        <span class="sep">{"|"}</span>
                        <span class="subtitle">{"opentelemetry trace viewer"}</span>
                    </>
                }
            }}
        </header>
    }
}
