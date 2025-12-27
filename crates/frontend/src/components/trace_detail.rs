use shared::{Span, Trace};
use yew::prelude::*;

use super::{DetailTab, SpanDetail, TimelineCanvas, WaterfallCanvas};

#[derive(Properties, PartialEq)]
pub struct TraceDetailProps {
    pub trace: Option<Trace>,
    pub tab: DetailTab,
}

#[function_component(TraceDetailView)]
pub fn trace_detail_view(props: &TraceDetailProps) -> Html {
    let hovered_span = use_state(|| Option::<String>::None);
    let selected_span = use_state(|| Option::<Span>::None);

    if let Some(trace) = &props.trace {
        html! {
            <div class="trace-detail-view">
                <div class="content-area">
                    <div class="canvas-container">
                        {match props.tab {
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
