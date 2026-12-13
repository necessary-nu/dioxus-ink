use crate::{
    Frame, Metrics,
    tree::{Node, NodeId, TerminalTree},
};
use dioxus_core::{
    dioxus_vdom::{AttributeValue, IntoAttributeValue},
    prelude::*,
};

/// Reactive bounds in the parent box's coordinates, before scrolling.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BoxMetrics {
    pub left: i32,
    pub top: i32,
    pub width: usize,
    pub height: usize,
    pub client_width: usize,
    pub client_height: usize,
}

/// A component-scoped reference to one live box. Attach with `box_ref: handle`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct BoxRef {
    current: CopyValue<Option<(NodeId, Metrics)>>,
    local: Signal<Option<BoxMetrics>>,
}

/// Create a stable handle independent of string IDs and sibling order.
pub fn use_box_ref() -> BoxRef {
    use_hook(|| BoxRef {
        current: CopyValue::new(None),
        local: Signal::new(None),
    })
}

/// Read absolute layout coordinates before scrolling, excluding permanent rows.
/// An absent handle, a pending first layout or a detach yields zeros. Use
/// [`BoxRef::measure`] to distinguish those cases from a mounted zero-size box.
// [spec:dtui:req:ink.hooks.geometry]
pub fn measure_element(target: impl Into<Option<BoxRef>>) -> Metrics {
    let measured = target.into().and_then(BoxRef::measure);
    measured.unwrap_or_default()
}

/// A mounted box handle reports local bounds. The legacy string lookup reports absolute bounds.
pub trait BoxMetricsTarget {
    type Bounds;
    fn subscribe(self, app: super::App) -> Option<Self::Bounds>;
}

impl BoxMetricsTarget for BoxRef {
    type Bounds = BoxMetrics;
    fn subscribe(self, _: super::App) -> Option<Self::Bounds> {
        self.metrics()
    }
}

impl<S: AsRef<str> + ?Sized> BoxMetricsTarget for &S {
    type Bounds = Metrics;
    fn subscribe(self, app: super::App) -> Option<Self::Bounds> {
        app.metrics.read().get(self.as_ref()).copied()
    }
}

/// Subscribe to one box by passing its [`BoxRef`]. Detaching reports None and
/// a replacement with unchanged local geometry does not notify subscribers.
pub fn use_box_metrics<T: BoxMetricsTarget>(target: T) -> Option<T::Bounds> {
    let app = super::use_app();
    target.subscribe(app)
}

impl IntoAttributeValue for BoxRef {
    fn into_value(self) -> AttributeValue {
        AttributeValue::any_value(self)
    }
}

impl BoxRef {
    /// The mounted node in this renderer's current frame, without subscribing.
    pub fn node_id(self) -> Option<NodeId> {
        (*self.current.try_peek().ok()?).map(|(id, _)| id)
    }

    /// Snapshot the latest absolute layout without subscribing to changes.
    pub fn measure(self) -> Option<Metrics> {
        (*self.current.try_peek().ok()?).map(|(_, bounds)| bounds)
    }

    /// Returns true if the 0-based `(x, y)` cell falls inside this box's last laid-out bounds.
    pub fn contains(self, x: usize, y: usize) -> bool {
        self.measure().is_some_and(|m| m.contains(x, y))
    }

    /// Subscribe to local geometry. Returns None before layout and after detach.
    pub fn metrics(self) -> Option<BoxMetrics> {
        *self.local.try_read().ok()?
    }

    fn from_node(node: &Node) -> Option<Self> {
        let AttributeValue::Any(value) = node.attr("box_ref")? else {
            return None;
        };
        value.as_ref().as_any().downcast_ref::<Self>().copied()
    }

    fn update_measure(mut self, current: Option<(NodeId, Metrics)>) {
        if let Ok(mut snapshot) = self.current.try_write() {
            *snapshot = current;
        }
    }

    // [spec:dtui:req:ink.hooks.metrics]
    fn update(mut self, current: Option<(NodeId, Metrics)>, local: Option<BoxMetrics>) {
        // A removed subtree can also own the handle, in which case both slots are gone.
        let Ok(mut snapshot) = self.current.try_write() else {
            return;
        };
        *snapshot = current;
        drop(snapshot);
        if *self.local.peek() != local {
            self.local.set(local);
        }
    }
}

#[derive(Default)]
pub(super) struct Attached(Vec<BoxRef>);

impl Attached {
    /// Update non-reactive measurement snapshots without triggering reactive `use_box_metrics` renders.
    pub(super) fn commit_measurements(&mut self, tree: &TerminalTree, frame: &Frame) {
        let previous = self.0.len();
        for (&id, &bounds) in &frame.metrics {
            let Some(handle) = BoxRef::from_node(&tree[id]) else {
                continue;
            };
            handle.update_measure(Some((id, bounds)));
            self.0.push(handle);
        }
        for handle in self.0.drain(..previous) {
            if let Some(id) = handle.node_id()
                && (frame.measure(id).is_none() || BoxRef::from_node(&tree[id]) != Some(handle))
            {
                handle.update_measure(None);
            }
        }
    }

    // [spec:dtui:req:ink.layout.refs]
    pub(super) fn commit(&mut self, tree: &TerminalTree, frame: &Frame) {
        let previous = self.0.len();
        for (&id, &bounds) in &frame.metrics {
            let Some(handle) = BoxRef::from_node(&tree[id]) else {
                continue;
            };
            let parent = tree[id]
                .parent
                .and_then(|id| frame.measure(id))
                .unwrap_or_default();
            let local = BoxMetrics {
                left: bounds.x - parent.x,
                top: bounds.y - parent.y,
                width: bounds.width,
                height: bounds.height,
                client_width: bounds.client_width,
                client_height: bounds.client_height,
            };
            handle.update(Some((id, bounds)), Some(local));
            self.0.push(handle);
        }
        // Check the previous handles only after replacements have their new node IDs.
        for handle in self.0.drain(..previous) {
            if let Some(id) = handle.node_id()
                && (frame.measure(id).is_none() || BoxRef::from_node(&tree[id]) != Some(handle))
            {
                handle.update(None, None);
            }
        }
    }
}
