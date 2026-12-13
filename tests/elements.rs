use dioxus_ink::elements::Tag;
use dioxus_ink::prelude::*;
use dioxus_renderer_oracle::{EditSummary, RendererOracle, SnapshotNode};

#[component]
fn Counter() -> Element {
    let count = use_signal(|| 0);
    provide_context(count);

    rsx! {
        column {
            text { "Build" }
            row {
                text { "Completed" }
                text { "{count}" }
            }
        }
    }
}

#[derive(Debug, PartialEq)]
enum Node {
    Element(Tag, Vec<Node>),
    Content(String),
}

fn read_node(node: SnapshotNode) -> Node {
    match node {
        SnapshotNode::Text(value) => Node::Content(value),
        SnapshotNode::Element { tag, children, .. } => {
            let kind = Tag::from_name(&tag).expect("unknown terminal tag");
            Node::Element(kind, children.into_iter().map(read_node).collect())
        }
    }
}

fn expected(count: i32) -> Node {
    use Node::{Content, Element};
    let label = |s: &str| Element(Tag::Text, vec![Content(s.into())]);
    Element(
        Tag::Column,
        vec![
            label("Build"),
            Element(
                Tag::Row,
                vec![label("Completed"), label(&count.to_string())],
            ),
        ],
    )
}

// [spec:dtui:req:elements.rsx/test]
#[test]
fn nested_terminal_elements_patch_only_changed_text() -> Result<(), String> {
    struct Frames {
        initial: Vec<Node>,
        updates: Vec<(EditSummary, Vec<Node>)>,
    }

    fn render_counter() -> Frames {
        let mut dom = VirtualDom::new(Counter);
        let mut renderer = RendererOracle::new();
        renderer.rebuild(&mut dom);
        let initial = renderer.snapshot().into_iter().map(read_node).collect();
        let mut updates = Vec::new();

        for count in [1, 123, 0] {
            dom.in_scope(ScopeId::APP, || consume_context::<Signal<i32>>().set(count));
            updates.push((
                renderer.render(&mut dom),
                renderer.snapshot().into_iter().map(read_node).collect(),
            ));
        }

        Frames { initial, updates }
    }

    fn assert_counter(Frames { initial, updates }: Frames) -> Result<(), String> {
        if initial != [expected(0)] {
            return Err(format!("Unexpected initial tree {initial:#?}"));
        }
        let patch = EditSummary {
            set_texts: 1,
            ..Default::default()
        };
        let expected_updates = [1, 123, 0].map(|count| (patch.clone(), vec![expected(count)]));
        if updates != expected_updates {
            return Err(format!(
                "Expected one text patch per update, got {updates:#?}"
            ));
        }
        Ok(())
    }

    assert_counter(render_counter())
}
