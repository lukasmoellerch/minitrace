use shared::{Span, Trace};
use yew::prelude::*;

use super::{SpanDetail, TimelineCanvas, WaterfallCanvas};

#[derive(Clone, PartialEq, Copy)]
pub enum DetailTab {
    Timeline,
    Waterfall,
}

#[derive(Properties, PartialEq)]
pub struct TraceDetailProps {
    pub trace: Option<Trace>,
}

#[function_component(TraceDetailView)]
pub fn trace_detail_view(props: &TraceDetailProps) -> Html {
    let tab = use_state(|| DetailTab::Timeline);
    let hovered_span = use_state(|| Option::<String>::None);
    let selected_span = use_state(|| Option::<Span>::None);

    let set_timeline = {
        let tab = tab.clone();
        Callback::from(move |_: MouseEvent| tab.set(DetailTab::Timeline))
    };
    let set_waterfall = {
        let tab = tab.clone();
        Callback::from(move |_: MouseEvent| tab.set(DetailTab::Waterfall))
    };

    if let Some(trace) = &props.trace {
        html! {
            <div class="trace-detail-view">
                <div class="tabs">
                    <button
                        class={classes!((*tab == DetailTab::Timeline).then_some("active"))}
                        onclick={set_timeline}
                    >
                        {"timeline"}
                    </button>
                    <button
                        class={classes!((*tab == DetailTab::Waterfall).then_some("active"))}
                        onclick={set_waterfall}
                    >
                        {"waterfall"}
                    </button>
                </div>

                <div class="content-area">
                    <div class="canvas-container">
                        {match *tab {
                            DetailTab::Timeline => html! {
                                <TimelineCanvas
                                    trace={trace.clone()}
                                    hovered_span={(*hovered_span).clone()}
                                    on_hover={Callback::from({
                                        let hovered = hovered_span.clone();
                                        move |id| hovered.set(id)
                                    })}
                                    on_select={Callback::from({
                                        let selected = selected_span.clone();
                                        move |span| selected.set(span)
                                    })}
                                />
                            },
                            DetailTab::Waterfall => html! {
                                <WaterfallCanvas
                                    trace={trace.clone()}
                                    hovered_span={(*hovered_span).clone()}
                                    on_hover={Callback::from({
                                        let hovered = hovered_span.clone();
                                        move |id| hovered.set(id)
                                    })}
                                    on_select={Callback::from({
                                        let selected = selected_span.clone();
                                        move |span| selected.set(span)
                                    })}
                                />
                            },
                        }}
                    </div>

                    if let Some(span) = &*selected_span {
                        <SpanDetail span={span.clone()} on_close={Callback::from({
                            let selected = selected_span.clone();
                            move |_: MouseEvent| selected.set(None)
                        })} />
                    }
                </div>
            </div>
        }
    } else {
        html! {
            <div class="trace-detail-view">
                <div class="empty">{"trace not found"}</div>
            </div>
        }
    }
}
