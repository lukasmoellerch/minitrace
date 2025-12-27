use shared::{Span, SpanAttribute, SpanStatus};
use std::collections::BTreeMap;
use yew::prelude::*;

use crate::utils::format_duration;

#[derive(Properties, PartialEq)]
struct CollapsibleGroupProps {
    pub title: String,
    #[prop_or(true)]
    pub default_open: bool,
    #[prop_or_default]
    pub children: Children,
}

#[function_component(CollapsibleGroup)]
fn collapsible_group(props: &CollapsibleGroupProps) -> Html {
    let is_open = use_state(|| props.default_open);
    let toggle = {
        let is_open = is_open.clone();
        Callback::from(move |_e: MouseEvent| is_open.set(!*is_open))
    };

    html! {
        <div class="attr-group">
            <div
                class={classes!(
                    "group-header",
                    "collapsible-header",
                    (!*is_open).then_some("collapsed")
                )}
                onclick={toggle}
            >
                {&props.title}
            </div>
            if *is_open {
                <div class="group-content">
                    {for props.children.iter()}
                </div>
            }
        </div>
    }
}

#[derive(Properties, PartialEq)]
pub struct SpanDetailProps {
    pub span: Span,
    pub on_close: Callback<MouseEvent>,
}

/// A tree node for nested attributes
#[derive(Clone, PartialEq)]
enum AttrNode {
    Value(String),
    Group(Vec<(String, AttrNode)>),
}

#[derive(Properties, PartialEq)]
struct AttrNodeViewProps {
    pub name: String,
    pub node: AttrNode,
    pub depth: usize,
}

#[function_component(AttrNodeView)]
fn attr_node_view(props: &AttrNodeViewProps) -> Html {
    // Hooks must be called unconditionally (top-level of the function component),
    // even if the state is only used by certain match arms.
    let is_open = use_state(|| true);
    let toggle = {
        let is_open = is_open.clone();
        Callback::from(move |_e: MouseEvent| is_open.set(!*is_open))
    };

    let display_name = if props.name == "_value" {
        "value".to_string()
    } else {
        props.name.clone()
    };

    match &props.node {
        AttrNode::Value(value) => {
            html! {
                <div class="detail-row" style={format!("padding-left: {}px", 12 + props.depth * 12)}>
                    <span class="label">{display_name}</span>
                    <span class="value">{value}</span>
                </div>
            }
        }
        AttrNode::Group(children) => {
            html! {
                <div class="attr-nested">
                    <div
                        class={classes!(
                            "nested-header",
                            "collapsible-header",
                            (!*is_open).then_some("collapsed")
                        )}
                        style={format!("padding-left: {}px", 12 + props.depth * 12)}
                        onclick={toggle}
                    >
                        {display_name}
                    </div>
                    if *is_open {
                        <div class="nested-content">
                            {for children.iter().map(|(k, v)| html! {
                                <AttrNodeView name={k.clone()} node={v.clone()} depth={props.depth + 1} />
                            })}
                        </div>
                    }
                </div>
            }
        }
    }
}

/// Build a nested tree from dot-separated attribute keys
fn build_attr_tree(attributes: &[SpanAttribute]) -> Vec<(String, AttrNode)> {
    let mut top_level: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();

    for attr in attributes {
        if let Some(dot_pos) = attr.key.find('.') {
            let prefix = &attr.key[..dot_pos];
            let rest = &attr.key[dot_pos + 1..];
            top_level
                .entry(prefix.to_string())
                .or_default()
                .push((rest.to_string(), attr.value.clone()));
        } else {
            top_level
                .entry(attr.key.clone())
                .or_default()
                .push((String::new(), attr.value.clone()));
        }
    }

    fn build_node(items: Vec<(String, String)>) -> AttrNode {
        if items.len() == 1 && items[0].0.is_empty() {
            return AttrNode::Value(items[0].1.clone());
        }

        let mut groups: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        for (key, value) in items {
            if key.is_empty() {
                groups
                    .entry("_value".to_string())
                    .or_default()
                    .push((String::new(), value));
            } else if let Some(dot_pos) = key.find('.') {
                let prefix = &key[..dot_pos];
                let rest = &key[dot_pos + 1..];
                groups
                    .entry(prefix.to_string())
                    .or_default()
                    .push((rest.to_string(), value));
            } else {
                groups.entry(key).or_default().push((String::new(), value));
            }
        }

        let children: Vec<(String, AttrNode)> = groups
            .into_iter()
            .map(|(k, v)| (k, build_node(v)))
            .collect();

        AttrNode::Group(children)
    }

    let priority = ["http", "code", "thread", "otel"];
    let mut result: Vec<(String, AttrNode)> = top_level
        .into_iter()
        .map(|(k, v)| (k, build_node(v)))
        .collect();

    result.sort_by(|a, b| {
        let a_pri = priority.iter().position(|&p| p == a.0).unwrap_or(99);
        let b_pri = priority.iter().position(|&p| p == b.0).unwrap_or(99);
        a_pri.cmp(&b_pri).then_with(|| a.0.cmp(&b.0))
    });

    result
}

#[function_component(SpanDetail)]
pub fn span_detail(props: &SpanDetailProps) -> Html {
    let span = &props.span;
    let duration_ns = span.end_time_unix_nano - span.start_time_unix_nano;
    let duration_ms = duration_ns as f64 / 1_000_000.0;

    let attr_tree = build_attr_tree(&span.attributes);

    html! {
        <div class="span-detail-panel">
            <div class="panel-header">
                <span class="panel-title">{&span.name}</span>
                <button onclick={props.on_close.clone()}>{"×"}</button>
            </div>
            <div class="panel-body">
                // Basic span info
                <CollapsibleGroup title={"span".to_string()} default_open={true}>
                    <div class="detail-row">
                        <span class="label">{"service"}</span>
                        <span class="value">{&span.service_name}</span>
                    </div>
                    <div class="detail-row">
                        <span class="label">{"name"}</span>
                        <span class="value">{&span.name}</span>
                    </div>
                    <div class="detail-row">
                        <span class="label">{"duration"}</span>
                        <span class="value">{format_duration(duration_ms)}</span>
                    </div>
                    <div class="detail-row">
                        <span class="label">{"status"}</span>
                        <span class={classes!("value", "status", match span.status {
                            SpanStatus::Ok => "ok",
                            SpanStatus::Error => "error",
                            SpanStatus::Unset => "unset",
                        })}>
                            {match span.status {
                                SpanStatus::Ok => "ok",
                                SpanStatus::Error => "error",
                                SpanStatus::Unset => "unset",
                            }}
                        </span>
                    </div>
                </CollapsibleGroup>

                // IDs
                <CollapsibleGroup title={"ids".to_string()} default_open={true}>
                    <div class="detail-row">
                        <span class="label">{"trace"}</span>
                        <span class="value mono">{&span.trace_id}</span>
                    </div>
                    <div class="detail-row">
                        <span class="label">{"span"}</span>
                        <span class="value mono">{&span.span_id}</span>
                    </div>
                    if let Some(parent) = &span.parent_span_id {
                        <div class="detail-row">
                            <span class="label">{"parent"}</span>
                            <span class="value mono">{parent}</span>
                        </div>
                    }
                </CollapsibleGroup>

                // Attributes tree
                if !attr_tree.is_empty() {
                    <CollapsibleGroup title={"attributes".to_string()} default_open={true}>
                        {for attr_tree.iter().map(|(name, node)| html! {
                            <AttrNodeView name={name.clone()} node={node.clone()} depth={0} />
                        })}
                    </CollapsibleGroup>
                }
            </div>
        </div>
    }
}
