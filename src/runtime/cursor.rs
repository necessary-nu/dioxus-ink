use super::use_app;
use dioxus_core::{
    dioxus_vdom::{
        DynamicNode, MountedVNode, ScopeId, VirtualDom, current_scope_id, generation,
        use_after_render,
    },
    prelude::*,
};
use std::{cell::Cell, collections::HashMap, rc::Rc};

#[derive(Clone)]
struct CursorSlot {
    token: usize,
    scope: ScopeId,
    pending: Rc<Cell<Option<(usize, Option<(usize, usize)>)>>>,
}

struct Entry {
    scope: ScopeId,
    position: Option<(usize, usize)>,
    dirty: bool,
    visible: bool,
}

#[derive(Default)]
pub(super) struct CursorState {
    next_token: usize,
    entries: HashMap<usize, Entry>,
    removed_visible: bool,
    committed: Option<(usize, usize)>,
}

impl CursorState {
    fn alloc(&mut self) -> usize {
        let token = self.next_token;
        self.next_token += 1;
        token
    }

    fn record_render(&mut self, token: usize, scope: ScopeId, position: Option<(usize, usize)>) {
        if let Some(entry) = self.entries.get_mut(&token) {
            entry.scope = scope;
            entry.position = position;
            entry.dirty = true;
        } else {
            self.entries.insert(
                token,
                Entry {
                    scope,
                    position,
                    dirty: true,
                    visible: false,
                },
            );
        }
    }

    fn remove(&mut self, token: usize) {
        if let Some(entry) = self.entries.remove(&token)
            && entry.visible
        {
            self.removed_visible = true;
        }
    }

    pub(super) fn has_pending_change(&self, current: Option<(usize, usize)>) -> bool {
        self.removed_visible
            || self.committed != current
            || self.entries.values().any(|entry| entry.dirty)
    }

    // [spec:dtui:req:ink.hooks.cursor]
    pub(super) fn commit(&mut self, dom: &VirtualDom) -> Option<(usize, usize)> {
        if self.entries.is_empty() {
            if self.removed_visible {
                self.removed_visible = false;
                self.committed = None;
            }
            return self.committed;
        }

        let mut foreground = HashMap::new();
        collect_foreground_scopes(dom, dom.base_scope().id(), &mut foreground);

        let mut updates = Vec::new();
        for (&token, entry) in &mut self.entries {
            if let Some(&rank) = foreground.get(&entry.scope) {
                if !entry.visible {
                    entry.visible = true;
                    entry.dirty = true;
                }
                if entry.dirty {
                    entry.dirty = false;
                    updates.push((rank, token, entry.position));
                }
            } else {
                if entry.visible {
                    entry.visible = false;
                    self.removed_visible = true;
                }
                entry.dirty = false;
            }
        }

        if self.removed_visible {
            self.removed_visible = false;
            self.committed = None;
        }

        // Post-order scope rank matches React's insertion effect commit order (children before parent).
        updates.sort_unstable_by_key(|&(rank, token, _)| (rank, token));
        for (_, _, position) in updates {
            self.committed = position;
        }

        self.committed
    }
}

pub(super) fn collect_foreground_scopes(
    dom: &VirtualDom,
    scope_id: ScopeId,
    order: &mut HashMap<ScopeId, usize>,
) {
    let Some(scope) = dom.get_scope(scope_id) else {
        return;
    };
    if let Some(root) = scope.try_mounted_root_node() {
        walk_vnode(dom, root, order);
    }
    let rank = order.len();
    order.insert(scope_id, rank);
}

fn walk_vnode(dom: &VirtualDom, vnode: MountedVNode<'_>, order: &mut HashMap<ScopeId, usize>) {
    for anchor in vnode.dynamic_anchors() {
        for slot in anchor.nodes() {
            match &*slot {
                DynamicNode::Component(component) => {
                    if let Some(child_scope) = component.mounted_scope_id(slot, vnode, dom) {
                        collect_foreground_scopes(dom, child_scope, order);
                    }
                }
                DynamicNode::Fragment(_) => {
                    for child in vnode.mounted_fragment_children(slot, dom) {
                        walk_vnode(dom, child, order);
                    }
                }
                DynamicNode::Text(_) => {}
            }
        }
    }
}

/// Request a visible cursor at `(x, y)` relative to the live region, or pass `None` to hide it.
/// Requests are published only when the component's render commits to the foreground tree.
// [spec:dtui:req:ink.hooks.cursor]
pub fn use_cursor(position: Option<(usize, usize)>) {
    let app = use_app();
    if app.headless {
        return;
    }
    let mut cursor = app.cursor;
    let slot = use_hook(|| {
        let token = cursor.write().alloc();
        let scope = current_scope_id();
        CursorSlot {
            token,
            scope,
            pending: Rc::new(Cell::new(None)),
        }
    });
    slot.pending.set(Some((generation(), position)));
    let pending = slot.pending.clone();
    let token = slot.token;
    let scope = slot.scope;
    use_after_render(move || {
        let Some((before, requested)) = pending.take() else {
            return;
        };
        // Dioxus advances generation only on Ok renders; suspended and errored renders leave it unchanged.
        if generation() > before
            && let Ok(mut state) = cursor.try_write()
        {
            state.record_render(token, scope, requested);
        }
    });
    use_drop(move || {
        if let Ok(mut state) = cursor.try_write() {
            state.remove(token);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use std::{
        cell::RefCell,
        io::{self, Write},
        task::{Poll, Waker},
    };

    #[derive(Clone, Default)]
    struct Gate(Rc<RefCell<GateState>>);

    #[derive(Default)]
    struct GateState {
        ready: bool,
        wakers: Vec<Waker>,
    }

    impl Gate {
        fn resolve(&self) {
            let wakers = {
                let mut state = self.0.borrow_mut();
                state.ready = true;
                std::mem::take(&mut state.wakers)
            };
            for waker in wakers {
                waker.wake();
            }
        }

        async fn wait(&self) {
            std::future::poll_fn(|cx| {
                let mut state = self.0.borrow_mut();
                if state.ready {
                    Poll::Ready(())
                } else {
                    state.wakers.push(cx.waker().clone());
                    Poll::Pending
                }
            })
            .await
        }
    }

    #[derive(Clone)]
    struct Capture(Rc<RefCell<Vec<u8>>>);

    impl Capture {
        fn new() -> Self {
            Self(Rc::new(RefCell::new(Vec::new())))
        }

        fn take(&self) -> String {
            String::from_utf8(std::mem::take(&mut *self.0.borrow_mut())).unwrap()
        }
    }

    impl Write for Capture {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.0.borrow_mut().extend_from_slice(data);
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[derive(Clone)]
    struct Harness {
        abandoned: Gate,
        resolvable: Gate,
        abandoned_runs: Rc<Cell<usize>>,
        peer_runs: Rc<Cell<usize>>,
    }

    #[component]
    fn CursorLeaf(pos: Option<(usize, usize)>) -> Element {
        use_cursor(pos);
        rsx! {}
    }

    #[component]
    fn SuspendedLeaf(pos: Option<(usize, usize)>, resolvable: bool) -> Element {
        let harness = consume_context::<Harness>();
        let gate = if resolvable {
            harness.resolvable.clone()
        } else {
            harness.abandoned_runs.set(harness.abandoned_runs.get() + 1);
            harness.abandoned.clone()
        };
        let mut ready = use_signal(|| false);
        use_cursor(pos);
        if !ready() {
            suspend(spawn(async move {
                gate.wait().await;
                ready.set(true);
            }))?;
        }
        rsx! {}
    }

    #[component]
    fn PeerLeaf(pos: Option<(usize, usize)>) -> Element {
        let harness = consume_context::<Harness>();
        harness.peer_runs.set(harness.peer_runs.get() + 1);
        use_cursor(pos);
        rsx! {}
    }

    #[component]
    fn Blocker(resolvable: bool) -> Element {
        let harness = consume_context::<Harness>();
        let gate = if resolvable {
            harness.resolvable.clone()
        } else {
            harness.abandoned.clone()
        };
        let mut ready = use_signal(|| false);
        if !ready() {
            suspend(spawn(async move {
                gate.wait().await;
                ready.set(true);
            }))?;
        }
        rsx! {}
    }

    #[component]
    fn ErroredLeaf(pos: Option<(usize, usize)>) -> Element {
        use_cursor(pos);
        Err(io::Error::other("aborted").into())
    }

    fn scene() -> Element {
        let mut stage = use_signal(|| '0');
        use_input(true, move |key| {
            if let KeyCode::Char(ch) = key.code {
                stage.set(ch);
            }
        });
        rsx! {
            row {
                text { "constant" }
                match stage() {
                    '0' => rsx! { CursorLeaf { pos: Some((2, 0)) } },
                    '1' => rsx! {
                        CursorLeaf { pos: Some((2, 0)) }
                        SuspenseBoundary {
                            fallback: |_| rsx! {},
                            SuspendedLeaf { pos: Some((9, 0)), resolvable: false }
                        }
                    },
                    '2' => rsx! {
                        CursorLeaf { pos: Some((2, 0)) }
                        SuspenseBoundary {
                            fallback: |_| rsx! {},
                            PeerLeaf { pos: Some((8, 0)) }
                            Blocker { resolvable: false }
                        }
                    },
                    '3' => rsx! {
                        SuspenseBoundary {
                            fallback: |_| rsx! {},
                            SuspendedLeaf { pos: Some((9, 0)), resolvable: false }
                        }
                    },
                    '4' => rsx! { CursorLeaf { pos: Some((5, 0)) } },
                    '5' => rsx! { CursorLeaf { pos: None } },
                    '6' => rsx! {
                        SuspenseBoundary {
                            fallback: |_| rsx! {},
                            PeerLeaf { pos: Some((6, 0)) }
                            Blocker { resolvable: true }
                        }
                    },
                    'e' => rsx! {
                        CursorLeaf { pos: Some((2, 0)) }
                        ErrorBoundary {
                            handle_error: |_| rsx! {},
                            ErroredLeaf { pos: Some((7, 0)) }
                        }
                    },
                    _ => rsx! {},
                }
            }
        }
    }

    // [spec:dtui:req:ink.hooks.cursor/test]
    #[test]
    fn only_committed_renders_affect_visible_cursor() -> Result<(), String> {
        struct Step {
            name: &'static str,
            cursor: Option<(usize, usize)>,
            bytes: String,
        }

        struct Run {
            incremental: bool,
            pre_mount_cursor: Option<(usize, usize)>,
            pre_mount_bytes: String,
            steps: Vec<Step>,
            abandoned_runs: usize,
            peer_runs: usize,
        }

        fn drive(incremental: bool) -> Run {
            let harness = Harness {
                abandoned: Gate::default(),
                resolvable: Gate::default(),
                abandoned_runs: Rc::new(Cell::new(0)),
                peer_runs: Rc::new(Cell::new(0)),
            };
            let capture = Capture::new();
            let dom = VirtualDom::new(scene);
            dom.provide_root_context(harness.clone());
            let options = Options {
                columns: 20,
                rows: 10,
                interactive: true,
                stdout_is_tty: true,
                screen_reader: false,
                incremental,
                max_fps: 1000,
                concurrent: true,
                ..Options::default()
            };
            let mut renderer = Renderer::mount(dom, capture.clone(), options).unwrap();
            let pre_mount_cursor = renderer.output.cursor;
            let pre_mount_bytes = capture.take();
            let mut steps = Vec::new();
            renderer.flush_concurrent().unwrap();
            steps.push(Step {
                name: "initial",
                cursor: renderer.output.cursor,
                bytes: capture.take(),
            });

            for (ch, name) in [
                ('1', "suspended-direct"),
                ('2', "suspended-sibling"),
                ('e', "errored"),
                ('3', "suspended-only"),
                ('4', "replacement"),
                ('5', "explicit-clear"),
                ('6', "resolve-pending"),
            ] {
                renderer
                    .input(Input::Key(Key::press(KeyCode::Char(ch))))
                    .unwrap();
                renderer.flush_concurrent().unwrap();
                steps.push(Step {
                    name,
                    cursor: renderer.output.cursor,
                    bytes: capture.take(),
                });
            }

            harness.resolvable.resolve();
            renderer.flush_concurrent().unwrap();
            steps.push(Step {
                name: "resolved-sibling",
                cursor: renderer.output.cursor,
                bytes: capture.take(),
            });
            renderer.unmount().unwrap();
            Run {
                incremental,
                pre_mount_cursor,
                pre_mount_bytes,
                steps,
                abandoned_runs: harness.abandoned_runs.get(),
                peer_runs: harness.peer_runs.get(),
            }
        }

        fn check(
            Run {
                incremental,
                pre_mount_cursor,
                pre_mount_bytes,
                steps,
                abandoned_runs,
                peer_runs,
            }: Run,
        ) -> Result<(), String> {
            if pre_mount_cursor.is_some() || pre_mount_bytes.contains("constant") {
                return Err(format!(
                    "incremental={incremental} pre-mount leaked {pre_mount_cursor:?} / {pre_mount_bytes:?}"
                ));
            }
            if abandoned_runs < 2 || peer_runs < 2 {
                return Err(format!(
                    "expected suspended renders to run (abandoned={abandoned_runs}, peer={peer_runs})"
                ));
            }
            let expected: &[(&str, Option<(usize, usize)>, bool, bool)] = &[
                ("initial", Some((2, 0)), false, true),
                ("suspended-direct", Some((2, 0)), true, false),
                ("suspended-sibling", Some((2, 0)), true, false),
                ("errored", Some((2, 0)), true, false),
                ("suspended-only", None, false, false),
                ("replacement", Some((5, 0)), false, false),
                ("explicit-clear", None, false, false),
                ("resolve-pending", None, true, false),
                ("resolved-sibling", Some((6, 0)), false, false),
            ];
            if steps.len() != expected.len() {
                return Err(format!(
                    "incremental={incremental} step count {} != {}",
                    steps.len(),
                    expected.len()
                ));
            }
            for (step, &(name, cursor, silent, writes_text)) in steps.iter().zip(expected) {
                if step.name != name || step.cursor != cursor {
                    return Err(format!(
                        "incremental={incremental} {name}: cursor={:?}, expected {cursor:?}",
                        step.cursor
                    ));
                }
                if step.bytes.is_empty() != silent {
                    return Err(format!(
                        "incremental={incremental} {name}: bytes={:?}, expected silent={silent}",
                        step.bytes
                    ));
                }
                if step.bytes.contains("constant") != writes_text {
                    return Err(format!(
                        "incremental={incremental} {name}: unexpected text write in {:?}",
                        step.bytes
                    ));
                }
            }
            Ok(())
        }

        for incremental in [false, true] {
            check(drive(incremental))?;
        }
        Ok(())
    }

    #[test]
    fn same_commit_owner_swap_keeps_replacement_cursor() {
        #[component]
        fn Owner(pos: (usize, usize)) -> Element {
            use_cursor(Some(pos));
            rsx! {}
        }

        fn swap_app() -> Element {
            let mut swapped = use_signal(|| false);
            use_input(true, move |_| swapped.set(true));
            let (id, pos) = if swapped() {
                ("second", (5, 0))
            } else {
                ("first", (2, 0))
            };
            rsx! {
                row {
                    text { "constant" }
                    for key in [id] {
                        Owner { key: "{key}", pos }
                    }
                }
            }
        }

        let options = Options {
            columns: 20,
            rows: 4,
            interactive: true,
            stdout_is_tty: true,
            screen_reader: false,
            ..Options::default()
        };
        let mut renderer = Renderer::mount(VirtualDom::new(swap_app), io::sink(), options).unwrap();
        assert_eq!(renderer.output.cursor, Some((2, 0)));
        renderer
            .input(Input::Key(Key::press(KeyCode::Enter)))
            .unwrap();
        renderer.render().unwrap();
        assert_eq!(renderer.output.cursor, Some((5, 0)));
        renderer.unmount().unwrap();
    }

    #[test]
    fn resuspending_owner_yields_to_fallback_then_restores() {
        #[component]
        fn FallbackCursor() -> Element {
            use_cursor(Some((1, 0)));
            rsx! { text { "constant" } }
        }

        #[component]
        fn Resuspending() -> Element {
            let gate = consume_context::<Gate>();
            let mut phase = use_signal(|| 0u8);
            use_input(true, move |_| phase.set(1));
            match phase() {
                0 => use_cursor(Some((2, 0))),
                1 => {
                    use_cursor(Some((9, 0)));
                    suspend(spawn(async move {
                        gate.wait().await;
                        phase.set(2);
                    }))?;
                }
                _ => use_cursor(Some((4, 0))),
            }
            rsx! { text { "constant" } }
        }

        fn app() -> Element {
            rsx! {
                SuspenseBoundary {
                    fallback: |_| rsx! { FallbackCursor {} },
                    Resuspending {}
                }
            }
        }

        let gate = Gate::default();
        let dom = VirtualDom::new(app);
        dom.provide_root_context(gate.clone());
        let options = Options {
            columns: 20,
            rows: 4,
            interactive: true,
            stdout_is_tty: true,
            screen_reader: false,
            max_fps: 1000,
            ..Options::default()
        };
        let mut renderer = Renderer::mount(dom, io::sink(), options).unwrap();
        assert_eq!(renderer.output.cursor, Some((2, 0)));

        renderer
            .input(Input::Key(Key::press(KeyCode::Enter)))
            .unwrap();
        renderer.render().unwrap();
        assert_eq!(renderer.output.cursor, Some((1, 0)));

        gate.resolve();
        renderer.flush_concurrent().unwrap();
        assert_eq!(renderer.output.cursor, Some((4, 0)));
        renderer.unmount().unwrap();
    }
}
