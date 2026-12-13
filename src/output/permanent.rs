use crate::{
    prelude::*,
    tree::{Node, NodeId},
};
use dioxus_vdom::AttributeValue;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq)]
struct Batch {
    committed: CopyValue<usize>,
    start: usize,
    end: usize,
}

/// Render only newly appended items with their absolute indices. A shorter
/// list resets the next index without erasing scrollback. Key the component
/// that owns this hook to begin a new list.
pub fn use_static_items<T>(items: &[T], mut render: impl FnMut(&T, usize) -> Element) -> Element {
    let committed = use_hook(|| CopyValue::new(0));
    let start = *committed.peek();
    let batch = Batch {
        committed,
        start,
        end: items.len(),
    };
    rsx! {
        permanent { "static_batch": AttributeValue::any_value(batch),
            for (index, item) in items.iter().enumerate().skip(start) {
                {render(item, index)}
            }
        }
    }
}

fn batch(node: &Node) -> Option<Batch> {
    let AttributeValue::Any(value) = node.attr("static_batch")? else {
        return None;
    };
    value.as_ref().as_any().downcast_ref::<Batch>().copied()
}

impl TerminalTree {
    fn groups(
        &self,
        ids: &[NodeId],
        reader: bool,
        visible: bool,
        groups: &mut Vec<(NodeId, bool)>,
    ) {
        for &id in ids {
            let node = &self[id];
            if reader && node.skip_reader_children() {
                continue;
            }
            let visible = visible && node.string("display") != Some("none");
            if node.tag() == Some("permanent") {
                groups.push((id, visible));
            } else {
                self.groups(&node.children, reader, visible, groups);
            }
        }
    }

    // [spec:dtui:req:ink.text.static-items]
    pub(crate) fn pending(
        &self,
        lengths: &HashMap<NodeId, usize>,
        reader: bool,
    ) -> Vec<(NodeId, &[NodeId])> {
        let mut groups = vec![];
        self.groups(self.roots(), reader, true, &mut groups);
        groups
            .into_iter()
            .filter_map(|(id, visible)| {
                let node = &self[id];
                let fresh = if let Some(batch) = batch(node) {
                    if batch.start != *batch.committed.peek() || batch.start == batch.end {
                        return None;
                    }
                    node.children.as_slice()
                } else {
                    let start = lengths.get(&id).copied().unwrap_or_default();
                    if start == node.children.len() {
                        return None;
                    }
                    node.children.get(start..).unwrap_or_default()
                };
                // Commit hidden items without printing them so making a
                // group visible cannot replay a hidden batch.
                Some((id, if visible { fresh } else { &[] }))
            })
            .collect()
    }

    fn active_permanent(&self, id: NodeId, reader: bool) -> bool {
        let mut current = Some(id);
        while let Some(node_id) = current {
            let Some(node) = self.get(node_id) else {
                return false;
            };
            if reader && node.skip_reader_children() {
                return false;
            }
            current = node.parent;
        }
        true
    }

    // An empty batch can still move the index backwards. Advance only after
    // a successful write so a failed draw can retry the same items.
    pub(super) fn commit_items(
        &self,
        lengths: &mut HashMap<NodeId, usize>,
        groups: &[(NodeId, &[NodeId])],
        reader: bool,
    ) {
        lengths.retain(|&id, _| self.active_permanent(id, reader));
        for &(id, _) in groups {
            if let Some(mut batch) = batch(&self[id]) {
                *batch.committed.write() = batch.end;
            } else {
                lengths.insert(id, self[id].children.len());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::Output;
    use std::io::{self, Write};

    #[test]
    fn a_rejected_batch_is_still_available_for_retry() {
        #[derive(Default)]
        struct Retry {
            failed: bool,
            bytes: Vec<u8>,
        }
        impl Write for Retry {
            fn write(&mut self, data: &[u8]) -> io::Result<usize> {
                if !self.failed {
                    self.failed = true;
                    return Err(io::ErrorKind::WouldBlock.into());
                }
                self.bytes.write(data)
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        fn app() -> Element {
            use_static_items(&["a", "b"], |item, i| rsx! { text { "{i}{item}" } })
        }
        let mut tree = TerminalTree::default();
        let mut dom = VirtualDom::new(app);
        dom.rebuild(&mut tree);
        let mut output = Output::new(Retry::default(), Options::default()).unwrap();
        assert!(
            matches!(output.draw(&tree, None), Err(e) if e.kind() == io::ErrorKind::WouldBlock)
        );
        output.draw(&tree, None).unwrap();
        output.draw(&tree, None).unwrap();
        assert_eq!(output.writer.bytes, b"0a\n1b\n");
    }
}
