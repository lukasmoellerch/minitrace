use shared::{Span, SpanAttribute, SpanStatus};
use std::collections::BTreeMap;
use yew::prelude::*;

use crate::utils::format_duration;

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

/// Render an attribute node recursively
fn render_attr_node(name: &str, node: &AttrNode, depth: usize) -> Html {
    match node {
        AttrNode::Value(value) => {
            html! {
                <div class="detail-row" style={format!("padding-left: {}px", 12 + depth * 12)}>
                    <span class="label">{name}</span>
                    <span class="value">{value}</span>
                </div>
            }
        }
        AttrNode::Group(children) => {
            html! {
                <div class="attr-nested">
                    <div class="nested-header" style={format!("padding-left: {}px", 12 + depth * 12)}>
                        {name}
                    </div>
                    {for children.iter().map(|(k, v)| render_attr_node(k, v, depth + 1))}
                </div>
            }
        }
    }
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
                <div class="attr-group">
                    <div class="group-header">{"span"}</div>
                    <div class="group-content">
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
                    </div>
                </div>

                // IDs
                <div class="attr-group">
                    <div class="group-header">{"ids"}</div>
                    <div class="group-content">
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
                    </div>
                </div>

                // Attributes tree
                if !attr_tree.is_empty() {
                    <div class="attr-group">
                        <div class="group-header">{"attributes"}</div>
                        <div class="group-content">
                            {for attr_tree.iter().map(|(name, node)| render_attr_node(name, node, 0))}
                        </div>
                    </div>
                }
            </div>
        </div>
    }
}
