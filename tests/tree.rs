use dioxus_ink::{
    prelude::*,
    tree::{Kind, NodeId, TerminalTree},
};
use dioxus_renderer_oracle::{RendererOracle, SnapshotAttr, SnapshotNode};
use dioxus_vdom::AttributeValue;
use std::collections::BTreeMap;

fn list(initial: String) -> Element {
    let items = use_signal(|| initial);
    provide_context(items);
    let value = items();
    let reversed = value.starts_with('c');
    rsx! {
        column { "label": "items", "selected": reversed.then_some("yes"),
            for key in value.chars() {
                row { key: "{key}", "id": "{key}", "length": value.len() as i64,
                    text { "item {key}" }
                }
            }
            if reversed {
                text { "reversed" }
            } else {
                column { text { "normal" } }
            }
        }
    }
}

fn snapshot(tree: &TerminalTree, id: NodeId) -> SnapshotNode {
    let node = &tree[id];
    match &node.kind {
        Kind::Text(s) => SnapshotNode::Text(s.clone()),
        Kind::Element { tag, namespace } => SnapshotNode::Element {
            tag: tag.clone(),
            namespace: namespace.clone(),
            attrs: node
                .attributes
                .iter()
                .map(|((name, namespace), value)| SnapshotAttr {
                    name: name.clone(),
                    namespace: namespace.clone(),
                    value: match value {
                        AttributeValue::Text(s) => s.clone(),
                        AttributeValue::Int(n) => n.to_string(),
                        other => panic!("unexpected attribute {other:?}"),
                    },
                })
                .collect(),
            listeners: node.listeners.iter().cloned().collect(),
            children: node
                .children
                .iter()
                .map(|&child| {
                    assert_eq!(tree[child].parent, Some(id));
                    snapshot(tree, child)
                })
                .collect(),
        },
        Kind::Document => unreachable!(),
    }
}

// [spec:dtui:req:tree.mutations/test]
#[test]
fn keyed_updates_match_independent_mount_and_keep_survivors() -> Result<(), String> {
    struct Frame {
        keys: &'static str,
        actual: Vec<SnapshotNode>,
        expected: Vec<SnapshotNode>,
        ids: BTreeMap<String, NodeId>,
        removed: Vec<NodeId>,
    }
    struct Run {
        frames: Vec<Frame>,
    }

    fn render_list() -> Run {
        let mut frames = Vec::new();
        let mut prior = Vec::new();
        let mut dom = VirtualDom::new_with_props(list, "abc".into());
        let mut tree = TerminalTree::default();
        dom.rebuild(&mut tree);

        for keys in [
            "abc", "cab", "dcabe", "ca", "", "abcde", "edacb", "cba", "bc",
        ] {
            dom.in_scope(ScopeId::APP, || {
                consume_context::<Signal<String>>().set(keys.into())
            });
            dom.render_immediate(&mut tree);
            let mut fresh = VirtualDom::new_with_props(list, keys.into());
            let mut oracle = RendererOracle::new();
            oracle.rebuild(&mut fresh);
            let actual: Vec<_> = tree.roots().iter().map(|&id| snapshot(&tree, id)).collect();

            let mut current = BTreeMap::new();
            for &id in &tree[tree.roots()[0]].children {
                if let Some(AttributeValue::Text(key)) = tree[id].attr("id") {
                    current.insert(key.clone(), id);
                }
            }
            let removed = prior
                .into_iter()
                .filter(|&id| tree.get(id).is_none())
                .collect();
            prior = current.values().copied().collect();
            frames.push(Frame {
                keys,
                actual,
                expected: oracle.snapshot(),
                ids: current,
                removed,
            });
        }
        Run { frames }
    }

    fn assert_frames(Run { frames }: Run) -> Result<(), String> {
        let mut previous = BTreeMap::new();
        for Frame {
            keys,
            actual,
            expected,
            ids,
            removed,
        } in frames
        {
            if actual != expected || ids.len() != keys.len() {
                return Err(format!(
                    "fresh mount mismatch at {keys}: {actual:?} vs {expected:?}"
                ));
            }
            for (key, old) in previous {
                if ids
                    .get(&key)
                    .map_or(!removed.contains(&old), |&id| id != old)
                {
                    return Err(format!("lost identity or leaked node for {key} at {keys}"));
                }
            }
            previous = ids;
        }
        Ok(())
    }
    assert_frames(render_list())
}
