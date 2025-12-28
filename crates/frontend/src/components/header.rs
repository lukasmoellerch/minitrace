use shared::Trace;
use yew::prelude::*;
use yew_router::prelude::*;

use crate::routes::Route;
use crate::utils::{format_duration, format_relative_time};

#[derive(Clone, PartialEq, Copy)]
pub enum DetailTab {
    Timeline,
    Waterfall,
}

#[derive(Properties, PartialEq)]
pub struct HeaderProps {
    #[prop_or_default]
    pub trace: Option<Trace>,
    #[prop_or_default]
    pub tab: Option<DetailTab>,
    #[prop_or_default]
    pub on_tab_change: Option<Callback<DetailTab>>,
}

#[function_component(Header)]
pub fn header(props: &HeaderProps) -> Html {
    let navigator = use_navigator().unwrap();
    let route = use_route::<Route>();

    let on_back = {
        let navigator = navigator.clone();
        Callback::from(move |_: MouseEvent| {
            navigator.push(&Route::Traces);
        })
    };

    // Check if we're on a logs-related page
    let is_logs_page = matches!(route, Some(Route::Logs) | Some(Route::LogDetail { .. }));

    html! {
        <header class="header">
            {if let Some(trace) = &props.trace {
                html! {
                    <>
                        <button class="back-btn" onclick={on_back}>{"←"}</button>
                        <span class="header-trace-name">{&trace.root_span_name}</span>
                        <span class="sep">{"|"}</span>
                        <span class="header-trace-meta">
                            {format!("{} · {} spans · {} · {}",
                                trace.service_name,
                                trace.span_count,
                                format_duration(trace.duration_ms),
                                format_relative_time(trace.start_time)
                            )}
                        </span>
                        {if let (Some(tab), Some(on_change)) = (&props.tab, &props.on_tab_change) {
                            let on_timeline = {
                                let on_change = on_change.clone();
                                Callback::from(move |_: MouseEvent| on_change.emit(DetailTab::Timeline))
                            };
                            let on_waterfall = {
                                let on_change = on_change.clone();
                                Callback::from(move |_: MouseEvent| on_change.emit(DetailTab::Waterfall))
                            };
                            html! {
                                <div class="header-tabs">
                                    <button
                                        class={classes!((*tab == DetailTab::Timeline).then_some("active"))}
                                        onclick={on_timeline}
                                    >
                                        {"timeline"}
                                    </button>
                                    <button
                                        class={classes!((*tab == DetailTab::Waterfall).then_some("active"))}
                                        onclick={on_waterfall}
                                    >
                                        {"waterfall"}
                                    </button>
                                </div>
                            }
                        } else {
                            html! {}
                        }}
                    </>
                }
            } else {
                html! {
                    <>
                        <Link<Route> to={Route::Home} classes="logo">{"minitrace"}</Link<Route>>
                        <span class="sep">{"|"}</span>
                        <span class="subtitle">{"opentelemetry trace & log viewer"}</span>
                        <nav class="header-nav">
                            <Link<Route> 
                                to={Route::Traces} 
                                classes={classes!("nav-link", (!is_logs_page).then_some("active"))}
                            >
                                {"traces"}
                            </Link<Route>>
                            <Link<Route> 
                                to={Route::Logs} 
                                classes={classes!("nav-link", is_logs_page.then_some("active"))}
                            >
                                {"logs"}
                            </Link<Route>>
                        </nav>
                    </>
                }
            }}
        </header>
    }
}
