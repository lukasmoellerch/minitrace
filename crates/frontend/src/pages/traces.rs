use gloo_net::http::Request;
use gloo_timers::callback::Interval;
use shared::Trace;
use web_sys::js_sys;
use yew::prelude::*;

use crate::components::{Header, TraceListView};
use crate::constants::API_BASE;

#[function_component(TracesPage)]
pub fn traces_page() -> Html {
    let traces = use_state(Vec::<Trace>::new);
    let loading = use_state(|| true);
    let auto_refresh = use_state(|| true);
    let search_query = use_state(String::new);

    let fetch_traces = {
        let traces = traces.clone();
        let loading = loading.clone();
        let search_query = search_query.clone();
        Callback::from(move |_: ()| {
            let traces = traces.clone();
            let loading = loading.clone();
            let query = (*search_query).clone();
            wasm_bindgen_futures::spawn_local(async move {
                let url = if query.is_empty() {
                    format!("{}/traces", API_BASE)
                } else {
                    format!(
                        "{}/traces?q={}",
                        API_BASE,
                        js_sys::encode_uri_component(&query)
                    )
                };
                if let Ok(resp) = Request::get(&url).send().await {
                    if let Ok(fetched) = resp.json::<Vec<Trace>>().await {
                        traces.set(fetched);
                    }
                }
                loading.set(false);
            });
        })
    };

    // Initial fetch
    {
        let fetch_traces = fetch_traces.clone();
        use_effect_with((), move |_| {
            fetch_traces.emit(());
            || ()
        });
    }

    // Auto-refresh (depends on both auto_refresh and search_query so interval
    // gets recreated with fresh fetch_traces callback when query changes)
    {
        let fetch_traces = fetch_traces.clone();
        let query = (*search_query).clone();
        use_effect_with((*auto_refresh, query), move |(auto, _)| {
            let interval = if *auto {
                Some(Interval::new(2000, move || fetch_traces.emit(())))
            } else {
                None
            };
            move || drop(interval)
        });
    }

    // Re-fetch when search query changes
    {
        let fetch_traces = fetch_traces.clone();
        let query = (*search_query).clone();
        use_effect_with(query, move |_| {
            fetch_traces.emit(());
            || ()
        });
    }

    let on_clear = {
        let traces = traces.clone();
        Callback::from(move |_: MouseEvent| {
            let traces = traces.clone();
            wasm_bindgen_futures::spawn_local(async move {
                if Request::delete(&format!("{}/traces", API_BASE))
                    .send()
                    .await
                    .is_ok()
                {
                    traces.set(vec![]);
                }
            });
        })
    };

    let toggle_auto_refresh = {
        let auto_refresh = auto_refresh.clone();
        Callback::from(move |_: MouseEvent| auto_refresh.set(!*auto_refresh))
    };

    let on_search_input = {
        let search_query = search_query.clone();
        Callback::from(move |value: String| {
            search_query.set(value);
        })
    };

    html! {
        <>
            <Header />
            <main class="main">
                <TraceListView
                    traces={(*traces).clone()}
                    loading={*loading}
                    auto_refresh={*auto_refresh}
                    on_clear={on_clear}
                    on_toggle_auto_refresh={toggle_auto_refresh}
                    search_query={(*search_query).clone()}
                    on_search_input={on_search_input}
                />
            </main>
        </>
    }
}
