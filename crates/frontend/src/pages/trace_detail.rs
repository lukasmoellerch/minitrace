use gloo_net::http::Request;
use shared::Trace;
use yew::prelude::*;

use crate::components::{DetailTab, Header, TraceDetailView};
use crate::constants::API_BASE;

#[derive(Properties, PartialEq)]
pub struct TraceDetailPageProps {
    pub trace_id: String,
}

#[function_component(TraceDetailPage)]
pub fn trace_detail_page(props: &TraceDetailPageProps) -> Html {
    let trace = use_state(|| Option::<Trace>::None);
    let loading = use_state(|| true);
    let tab = use_state(|| DetailTab::Timeline);

    {
        let trace = trace.clone();
        let loading = loading.clone();
        let trace_id = props.trace_id.clone();
        use_effect_with(trace_id.clone(), move |_| {
            wasm_bindgen_futures::spawn_local(async move {
                let url = format!("{}/traces/{}", API_BASE, trace_id);
                if let Ok(resp) = Request::get(&url).send().await {
                    if let Ok(fetched) = resp.json::<Trace>().await {
                        trace.set(Some(fetched));
                    }
                }
                loading.set(false);
            });
            || ()
        });
    }

    let on_tab_change = {
        let tab = tab.clone();
        Callback::from(move |new_tab: DetailTab| tab.set(new_tab))
    };

    html! {
        <>
            <Header
                trace={(*trace).clone()}
                tab={Some(*tab)}
                on_tab_change={Some(on_tab_change)}
            />
            <main class="main">
                if *loading {
                    <div class="trace-detail-view">
                        <div class="empty">{"loading..."}</div>
                    </div>
                } else {
                    <TraceDetailView trace={(*trace).clone()} tab={*tab} />
                }
            </main>
        </>
    }
}
