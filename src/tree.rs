use dioxus_core::dioxus_vdom::{AttributeValue, BorrowedAttributeValue, ElementId, WriteMutations};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Index;

/// Stable within one tree, even when Dioxus recycles an ElementId.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct NodeId(u64);

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Document,
    Element {
        tag: String,
        namespace: Option<String>,
    },
    Text(String),
}

#[derive(Debug)]
pub struct Node {
    pub kind: Kind,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub attributes: BTreeMap<(String, Option<String>), AttributeValue>,
    pub listeners: BTreeSet<String>,
    pub element_id: Option<ElementId>,
}

impl Node {
    fn new(kind: Kind, parent: Option<NodeId>) -> Self {
        Self {
            kind,
            parent,
            children: Vec::new(),
            attributes: BTreeMap::new(),
            listeners: BTreeSet::new(),
            element_id: None,
        }
    }

    pub fn tag(&self) -> Option<&str> {
        match &self.kind {
            Kind::Element { tag, .. } => Some(tag),
            _ => None,
        }
    }

    pub fn attr(&self, name: &str) -> Option<&AttributeValue> {
        self.attributes
            .iter()
            .find_map(|((key, ns), v)| (key == name && ns.is_none()).then_some(v))
    }
}

/// Pass the same tree to VirtualDom::rebuild and subsequent render_immediate calls.
/// Detached template prototypes stay addressable but never appear under roots().
pub struct TerminalTree {
    nodes: HashMap<NodeId, Node>,
    ids: HashMap<ElementId, NodeId>,
    stack: Vec<NodeId>,
    next: u64,
    dirty: bool,
    pub(crate) subcell: RefCell<HashMap<NodeId, crate::text::Subcell>>,
}

impl Default for TerminalTree {
    fn default() -> Self {
        let root = NodeId(0);
        let mut document = Node::new(Kind::Document, None);
        document.element_id = Some(ElementId::ROOT);
        Self {
            nodes: HashMap::from([(root, document)]),
            ids: HashMap::from([(ElementId::ROOT, root)]),
            stack: vec![root],
            next: 1,
            dirty: false,
            subcell: RefCell::default(),
        }
    }
}

impl Index<NodeId> for TerminalTree {
    type Output = Node;

    fn index(&self, id: NodeId) -> &Node {
        &self.nodes[&id]
    }
}

impl TerminalTree {
    pub fn roots(&self) -> &[NodeId] {
        &self[NodeId(0)].children
    }

    pub fn get(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    fn top(&self) -> NodeId {
        *self.stack.last().expect("empty Dioxus mutation stack")
    }

    pub(crate) fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    fn node_mut(&mut self, id: NodeId) -> &mut Node {
        self.dirty = true;
        // A span mutation invalidates its enclosing text run. A change to
        // the containing box leaves the measured text itself untouched.
        let measured = self.subcell.get_mut();
        if !measured.is_empty() {
            let mut current = Some(id);
            while let Some(node) = current {
                if measured.remove(&node).is_some() {
                    break;
                }
                current = self.nodes[&node].parent;
            }
        }
        self.nodes.get_mut(&id).expect("unknown terminal node")
    }

    fn alloc(&mut self, node: Node) -> NodeId {
        let id = NodeId(self.next);
        self.next += 1;
        self.nodes.insert(id, node);
        id
    }

    fn copy_template(&mut self, source: NodeId, parent: Option<NodeId>) -> NodeId {
        let mut node = Node::new(self[source].kind.clone(), parent);
        node.attributes = self[source].attributes.clone();
        let id = self.alloc(node);
        for index in 0..self[source].children.len() {
            let child = self.copy_template(self[source].children[index], Some(id));
            self.node_mut(id).children.push(child);
        }
        id
    }

    fn position(&self, id: NodeId) -> (NodeId, usize) {
        let parent = self[id].parent.expect("detached anchor");
        let index = self[parent].children.iter().position(|&n| n == id).unwrap();
        (parent, index)
    }

    fn detach(&mut self, id: NodeId) {
        if self[id].parent.is_some() {
            let (parent, index) = self.position(id);
            self.node_mut(parent).children.remove(index);
            self.node_mut(id).parent = None;
        }
    }

    fn discard(&mut self, id: NodeId) {
        self.subcell.get_mut().remove(&id);
        let node = self.nodes.remove(&id).expect("removed node");
        if let Some(key) = node.element_id {
            self.ids.remove(&key);
        }
        for child in node.children {
            self.discard(child);
        }
    }

    fn take_nodes(&mut self, count: usize) -> Vec<NodeId> {
        let nodes = self.stack.split_off(self.stack.len() - count);
        // Detach moves before looking up the anchor's index. Its siblings can move too.
        for &node in &nodes {
            self.detach(node);
        }
        nodes
    }

    fn insert(&mut self, parent: NodeId, index: usize, nodes: Vec<NodeId>) {
        for &node in &nodes {
            self.node_mut(node).parent = Some(parent);
        }
        self.node_mut(parent).children.splice(index..index, nodes);
    }
}

// [spec:dtui:req:tree.mutations]
impl WriteMutations for TerminalTree {
    fn push_id(&mut self, id: ElementId) {
        self.stack.push(self.ids[&id]);
    }

    fn set_id(&mut self, id: ElementId) {
        let node = self.top();
        if let Some(previous) = self.node_mut(node).element_id.replace(id) {
            self.ids.remove(&previous);
        }
        if let Some(previous) = self.ids.insert(id, node) {
            self.node_mut(previous).element_id = None;
        }
    }

    fn child(&mut self, index: usize) {
        *self.stack.last_mut().unwrap() = self[self.top()].children[index];
    }

    fn pop(&mut self) {
        self.stack.pop().unwrap();
    }

    fn create_element(&mut self, tag: &str, namespace: Option<&str>) {
        let kind = Kind::Element {
            tag: tag.into(),
            namespace: namespace.map(str::to_owned),
        };
        let id = self.alloc(Node::new(kind, None));
        self.stack.push(id);
    }

    fn create_text(&mut self, value: &str) {
        let id = self.alloc(Node::new(Kind::Text(value.into()), None));
        self.stack.push(id);
    }

    fn clone(&mut self) {
        let id = self.copy_template(self.top(), None);
        *self.stack.last_mut().unwrap() = id;
    }

    fn append_children(&mut self, count: usize) {
        let nodes = self.take_nodes(count);
        let parent = self.top();
        self.insert(parent, self[parent].children.len(), nodes);
    }

    fn insert_before(&mut self, count: usize) {
        let nodes = self.take_nodes(count);
        let (parent, index) = self.position(self.top());
        self.insert(parent, index, nodes);
    }

    fn insert_after(&mut self, count: usize) {
        let nodes = self.take_nodes(count);
        let (parent, index) = self.position(self.top());
        self.insert(parent, index + 1, nodes);
    }

    fn replace_with(&mut self, count: usize) {
        let nodes = self.take_nodes(count);
        let (parent, index) = self.position(self.top());
        self.remove();
        self.insert(parent, index, nodes);
    }

    fn remove(&mut self) {
        let id = self.stack.pop().unwrap();
        self.detach(id);
        self.discard(id);
    }

    fn set_text(&mut self, value: &str) {
        let Kind::Text(content) = &mut self.node_mut(self.top()).kind else {
            panic!("set_text requires a text node");
        };
        value.clone_into(content);
    }

    fn set_attribute(&mut self, name: &str, ns: Option<&str>, value: BorrowedAttributeValue<'_>) {
        use BorrowedAttributeValue as V;
        let key = (name.to_owned(), ns.map(str::to_owned));
        let attrs = &mut self.node_mut(self.top()).attributes;
        let value = match value {
            V::Text(s) => AttributeValue::Text(s.into()),
            V::Bool(b) => AttributeValue::Bool(b),
            V::Float(f) => AttributeValue::Float(f),
            V::Int(n) => AttributeValue::Int(n),
            V::Any(v) => AttributeValue::Any(v.clone()),
            V::None => {
                attrs.remove(&key);
                return;
            }
        };
        attrs.insert(key, value);
    }

    fn add_event_listener(&mut self, name: &str) {
        self.node_mut(self.top()).listeners.insert(name.into());
    }

    fn remove_event_listener(&mut self, name: &str) {
        self.node_mut(self.top()).listeners.remove(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replacement_preserves_reassigned_ids() {
        let mut tree = TerminalTree::default();
        let key = ElementId::from_raw(1);
        tree.create_element("column", None);
        tree.create_text("obsolete");
        tree.set_id(key);
        tree.append_children(1);
        tree.append_children(1);
        let root = tree.roots()[0];
        let child = tree[root].children[0];
        tree.push_id(ElementId::ROOT);
        tree.child(0);
        tree.create_element("row", None);
        tree.set_id(key);
        tree.set_attribute("color", Some("style"), BorrowedAttributeValue::Text("red"));
        tree.add_event_listener("input");
        tree.create_text("sibling");
        tree.replace_with(2);
        tree.push_id(key);
        tree.remove_event_listener("input");
        tree.set_attribute("color", Some("style"), BorrowedAttributeValue::None);
        tree.pop();
        assert!(tree.get(child).is_none());
        assert_eq!(tree.roots().len(), 2);
        let row = &tree[tree.roots()[0]];
        assert_eq!(row.tag(), Some("row"));
        assert!(row.listeners.is_empty());
        assert!(row.attributes.is_empty());
    }

    #[test]
    fn template_clones_do_not_share_mutable_state() {
        let mut tree = TerminalTree::default();
        let template = ElementId::from_raw(1);
        tree.create_element("text", None);
        tree.set_id(template);
        tree.set_attribute("color", None, BorrowedAttributeValue::Text("red"));
        tree.create_text("first");
        tree.append_children(1);
        tree.pop();
        for _ in 0..2 {
            tree.push_id(template);
            tree.clone();
        }
        tree.append_children(2);
        tree.push_id(ElementId::ROOT);
        tree.child(1);
        tree.set_attribute("color", None, BorrowedAttributeValue::None);
        tree.child(0);
        tree.set_text("second");
        tree.pop();
        let [a, b] = tree.roots() else {
            panic!("expected two clones")
        };
        assert_eq!(
            tree[*a].attr("color"),
            Some(&AttributeValue::Text("red".into()))
        );
        assert_eq!(tree[*b].attr("color"), None);
        assert_eq!(tree[tree[*a].children[0]].kind, Kind::Text("first".into()));
        assert_eq!(tree[tree[*b].children[0]].kind, Kind::Text("second".into()));
        assert_eq!(tree.stack, [NodeId(0)]);
    }

    #[test]
    fn moving_siblings_resolves_anchor_after_detach() {
        let mut tree = TerminalTree::default();
        for i in 1..=4 {
            tree.create_text(&i.to_string());
            tree.set_id(ElementId::from_raw(i));
        }
        tree.append_children(4);
        let [a, b, c, d] = tree.roots() else {
            unreachable!()
        };
        let expected = [*c, *b, *d, *a];
        tree.push_id(ElementId::from_raw(3));
        tree.push_id(ElementId::from_raw(2));
        tree.push_id(ElementId::from_raw(1));
        tree.insert_after(2);
        tree.pop();
        tree.push_id(ElementId::from_raw(1));
        tree.push_id(ElementId::from_raw(4));
        tree.insert_before(1);
        tree.pop();
        assert_eq!(tree.roots(), expected);
    }
}
