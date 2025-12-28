use gloo_net::http::Request;
use gloo_timers::callback::Interval;
use shared::{LogRecord, PaginatedResponse};
use web_sys::js_sys;
use yew::prelude::*;

use crate::components::{Header, LogDetailPanel, LogListView};
use crate::constants::API_BASE;

const PAGE_SIZE: usize = 100;

#[function_component(LogsPage)]
pub fn logs_page() -> Html {
    let logs = use_state(Vec::<LogRecord>::new);
    let loading = use_state(|| true);
    let loading_more = use_state(|| false);
    let auto_refresh = use_state(|| true);
    let search_query = use_state(String::new);
    let selected_log = use_state(|| Option::<LogRecord>::None);
    let total_count = use_state(|| 0_usize);
    let has_more = use_state(|| false);
    let current_offset = use_state(|| 0_usize);

    // Fetch logs (initial or refresh - resets to first page)
    let fetch_logs = {
        let logs = logs.clone();
        let loading = loading.clone();
        let search_query = search_query.clone();
        let total_count = total_count.clone();
        let has_more = has_more.clone();
        let current_offset = current_offset.clone();
        Callback::from(move |_: ()| {
            let logs = logs.clone();
            let loading = loading.clone();
            let query = (*search_query).clone();
            let total_count = total_count.clone();
            let has_more = has_more.clone();
            let current_offset = current_offset.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let url = if query.is_empty() {
                    format!("{}/logs?offset=0&limit={}", API_BASE, PAGE_SIZE)
                } else {
                    format!(
                        "{}/logs?q={}&offset=0&limit={}",
                        API_BASE,
                        js_sys::encode_uri_component(&query),
                        PAGE_SIZE
                    )
                };
                if let Ok(resp) = Request::get(&url).send().await {
                    if let Ok(paginated) = resp.json::<PaginatedResponse<LogRecord>>().await {
                        logs.set(paginated.items);
                        total_count.set(paginated.total);
                        has_more.set(paginated.has_more);
                        current_offset.set(paginated.limit);
                    }
                }
                loading.set(false);
            });
        })
    };

    // Load more logs (pagination)
    let load_more = {
        let logs = logs.clone();
        let loading_more = loading_more.clone();
        let search_query = search_query.clone();
        let total_count = total_count.clone();
        let has_more = has_more.clone();
        let current_offset = current_offset.clone();
        Callback::from(move |_: ()| {
            let logs = logs.clone();
            let loading_more = loading_more.clone();
            let query = (*search_query).clone();
            let offset = *current_offset;
            let total_count = total_count.clone();
            let has_more = has_more.clone();
            let current_offset = current_offset.clone();

            // Don't load if already loading
            if *loading_more {
                return;
            }

            loading_more.set(true);
            wasm_bindgen_futures::spawn_local(async move {
                let url = if query.is_empty() {
                    format!("{}/logs?offset={}&limit={}", API_BASE, offset, PAGE_SIZE)
                } else {
                    format!(
                        "{}/logs?q={}&offset={}&limit={}",
                        API_BASE,
                        js_sys::encode_uri_component(&query),
                        offset,
                        PAGE_SIZE
                    )
                };
                if let Ok(resp) = Request::get(&url).send().await {
                    if let Ok(paginated) = resp.json::<PaginatedResponse<LogRecord>>().await {
                        // Append new logs to existing
                        let mut current_logs = (*logs).clone();
                        current_logs.extend(paginated.items);
                        logs.set(current_logs);
                        total_count.set(paginated.total);
                        has_more.set(paginated.has_more);
                        current_offset.set(offset + paginated.limit);
                    }
                }
                loading_more.set(false);
            });
        })
    };

    // Initial fetch
    {
        let fetch_logs = fetch_logs.clone();
        use_effect_with((), move |_| {
            fetch_logs.emit(());
            || ()
        });
    }

    // Auto-refresh (only refreshes first page to avoid complexity)
    {
        let fetch_logs = fetch_logs.clone();
        let query = (*search_query).clone();
        use_effect_with((*auto_refresh, query), move |(auto, _)| {
            let interval = if *auto {
                Some(Interval::new(2000, move || fetch_logs.emit(())))
            } else {
                None
            };
            move || drop(interval)
        });
    }

    // Re-fetch when search query changes (reset to first page)
    {
        let fetch_logs = fetch_logs.clone();
        let query = (*search_query).clone();
        use_effect_with(query, move |_| {
            fetch_logs.emit(());
            || ()
        });
    }

    let on_clear = {
        let logs = logs.clone();
        let selected_log = selected_log.clone();
        let total_count = total_count.clone();
        let has_more = has_more.clone();
        let current_offset = current_offset.clone();
        Callback::from(move |_: MouseEvent| {
            let logs = logs.clone();
            let selected_log = selected_log.clone();
            let total_count = total_count.clone();
            let has_more = has_more.clone();
            let current_offset = current_offset.clone();
            wasm_bindgen_futures::spawn_local(async move {
                if Request::delete(&format!("{}/logs", API_BASE))
                    .send()
                    .await
                    .is_ok()
                {
                    logs.set(vec![]);
                    selected_log.set(None);
                    total_count.set(0);
                    has_more.set(false);
                    current_offset.set(0);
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

    let on_select = {
        let selected_log = selected_log.clone();
        Callback::from(move |log: LogRecord| {
            selected_log.set(Some(log));
        })
    };

    let on_close_panel = {
        let selected_log = selected_log.clone();
        Callback::from(move |_: MouseEvent| {
            selected_log.set(None);
        })
    };

    html! {
        <>
            <Header />
            <main class="main">
                <div class="logs-content-area">
                    <LogListView
                        logs={(*logs).clone()}
                        loading={*loading}
                        auto_refresh={*auto_refresh}
                        on_clear={on_clear}
                        on_toggle_auto_refresh={toggle_auto_refresh}
                        search_query={(*search_query).clone()}
                        on_search_input={on_search_input}
                        on_select={on_select}
                        selected_log_id={(*selected_log).as_ref().map(|l| l.id.clone())}
                        total_count={*total_count}
                        has_more={*has_more}
                        on_load_more={Some(load_more)}
                        loading_more={*loading_more}
                    />
                    if let Some(log) = (*selected_log).clone() {
                        <LogDetailPanel log={log} on_close={on_close_panel} />
                    }
                </div>
            </main>
        </>
    }
}
