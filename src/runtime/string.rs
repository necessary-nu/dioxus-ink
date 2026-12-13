use super::{App, InputStream, cursor::collect_foreground_scopes, refs::Attached, use_app};
use crate::{
    ansi::Depth,
    layout::Target,
    tree::{NodeId, TerminalTree},
};
use dioxus_core::{
    dioxus_vdom::{CapturedError, ReactiveContext, current_scope_id, generation, use_after_render},
    prelude::*,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    io,
    rc::Rc,
};

const MAX_LAYOUT_PASSES: usize = 64;

type EffectFn = Box<dyn FnMut() -> io::Result<Option<LayoutCleanup>>>;

/// Teardown callback returned from [`use_layout_effect`].
/// Runs before the effect re-executes and when the owning component unmounts.
// [spec:dtui:req:ink.runtime.string]
pub struct LayoutCleanup(Box<dyn FnOnce()>);

impl<F: FnOnce() + 'static> From<F> for LayoutCleanup {
    fn from(cleanup: F) -> Self {
        Self(Box::new(cleanup))
    }
}

// [spec:dtui:req:ink.runtime.string]
pub trait LayoutEffectOutput {
    fn into_layout_effect(self) -> io::Result<Option<LayoutCleanup>>;
}

impl LayoutEffectOutput for () {
    fn into_layout_effect(self) -> io::Result<Option<LayoutCleanup>> {
        Ok(None)
    }
}

impl LayoutEffectOutput for LayoutCleanup {
    fn into_layout_effect(self) -> io::Result<Option<LayoutCleanup>> {
        Ok(Some(self))
    }
}

impl LayoutEffectOutput for Option<LayoutCleanup> {
    fn into_layout_effect(self) -> io::Result<Option<LayoutCleanup>> {
        Ok(self)
    }
}

impl LayoutEffectOutput for io::Result<()> {
    fn into_layout_effect(self) -> io::Result<Option<LayoutCleanup>> {
        self.map(|()| None)
    }
}

impl LayoutEffectOutput for io::Result<LayoutCleanup> {
    fn into_layout_effect(self) -> io::Result<Option<LayoutCleanup>> {
        self.map(Some)
    }
}

impl LayoutEffectOutput for io::Result<Option<LayoutCleanup>> {
    fn into_layout_effect(self) -> io::Result<Option<LayoutCleanup>> {
        self
    }
}

struct Entry {
    scope: ScopeId,
    reactive: ReactiveContext,
    rx: UnboundedReceiver<()>,
    callback: Rc<RefCell<Option<EffectFn>>>,
    cleanup: Rc<RefCell<Option<LayoutCleanup>>>,
    committed: bool,
    mounted: bool,
}

impl Entry {
    fn take_dirty(&mut self) -> bool {
        let mut dirty = false;
        while self.rx.try_recv().is_ok() {
            dirty = true;
        }
        dirty
    }

    fn peek_dirty(&mut self) -> bool {
        if self.take_dirty() {
            self.reactive.mark_dirty();
            true
        } else {
            false
        }
    }
}

#[derive(Default)]
pub(super) struct LayoutEffects {
    next_token: usize,
    entries: HashMap<usize, Entry>,
}

impl LayoutEffects {
    fn alloc(
        &mut self,
        scope: ScopeId,
        reactive: ReactiveContext,
        rx: UnboundedReceiver<()>,
        cleanup: Rc<RefCell<Option<LayoutCleanup>>>,
    ) -> usize {
        let token = self.next_token;
        self.next_token += 1;
        self.entries.insert(
            token,
            Entry {
                scope,
                reactive,
                rx,
                callback: Rc::new(RefCell::new(None)),
                cleanup,
                committed: false,
                mounted: false,
            },
        );
        token
    }

    fn set_callback(&mut self, token: usize, callback: EffectFn) {
        if let Some(entry) = self.entries.get(&token) {
            *entry.callback.borrow_mut() = Some(callback);
        }
    }

    fn mark_committed(&mut self, token: usize) {
        if let Some(entry) = self.entries.get_mut(&token) {
            entry.committed = true;
        }
    }

    fn remove(&mut self, token: usize) {
        self.entries.remove(&token);
    }

    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn has_pending(&mut self, dom: &VirtualDom) -> bool {
        if self.entries.is_empty() {
            return false;
        }
        let mut foreground = HashMap::new();
        collect_foreground_scopes(dom, dom.base_scope().id(), &mut foreground);
        self.entries.values_mut().any(|entry| {
            foreground.contains_key(&entry.scope)
                && ((!entry.mounted && entry.committed) || (entry.mounted && entry.peek_dirty()))
        })
    }

    // [spec:dtui:req:ink.runtime.string]
    pub(super) fn flush(mut state: CopyValue<Self>, dom: &VirtualDom) -> bool {
        if dom.in_scope(ScopeId::ROOT, || state.peek().entries.is_empty()) {
            return false;
        }
        let mut foreground = HashMap::new();
        collect_foreground_scopes(dom, dom.base_scope().id(), &mut foreground);

        let mut hidden_cleanups = Vec::new();
        let mut runnable = Vec::new();
        dom.in_scope(ScopeId::ROOT, || {
            let mut effects = state.write();
            for (&token, entry) in &mut effects.entries {
                if let Some(&rank) = foreground.get(&entry.scope) {
                    let dirty = if entry.mounted {
                        entry.take_dirty()
                    } else {
                        entry.committed
                    };
                    if dirty {
                        runnable.push((
                            rank,
                            token,
                            entry.scope,
                            entry.reactive.clone(),
                            entry.callback.clone(),
                            entry.cleanup.clone(),
                        ));
                    }
                } else if entry.mounted {
                    entry.mounted = false;
                    entry.reactive.clear_subscribers();
                    if let Some(cleanup) = entry.cleanup.borrow_mut().take() {
                        hidden_cleanups.push((entry.scope, cleanup));
                    }
                }
            }
        });

        for (scope, cleanup) in hidden_cleanups {
            if dom.get_scope(scope).is_some() {
                dom.in_scope(scope, || (cleanup.0)());
            } else {
                (cleanup.0)();
            }
        }

        if runnable.is_empty() {
            return false;
        }

        // Post-order scope rank matches React's child-before-parent layout effect order.
        runnable.sort_unstable_by_key(|&(rank, token, _, _, _, _)| (rank, token));
        for (_, token, scope, reactive, callback_slot, cleanup_slot) in runnable {
            if let Some(previous) = cleanup_slot.borrow_mut().take() {
                if dom.get_scope(scope).is_some() {
                    dom.in_scope(scope, || (previous.0)());
                } else {
                    (previous.0)();
                }
            }
            let Some(mut callback) = callback_slot.borrow_mut().take() else {
                continue;
            };
            let outcome = if dom.get_scope(scope).is_some() {
                dom.in_scope(scope, || reactive.reset_and_run_in(&mut callback))
            } else {
                reactive.reset_and_run_in(&mut callback)
            };
            if callback_slot.borrow().is_none() {
                *callback_slot.borrow_mut() = Some(callback);
            }
            dom.in_scope(ScopeId::ROOT, || {
                if let Ok(mut effects) = state.try_write()
                    && let Some(entry) = effects.entries.get_mut(&token)
                {
                    entry.mounted = true;
                }
            });
            match outcome {
                Ok(next_cleanup) => *cleanup_slot.borrow_mut() = next_cleanup,
                Err(error) => {
                    let target = if dom.get_scope(scope).is_some() {
                        scope
                    } else {
                        ScopeId::ROOT
                    };
                    dom.in_scope(target, || {
                        if let Some(errors) = try_consume_context::<ErrorContext>() {
                            errors.insert_error(error.into());
                        }
                    });
                }
            }
        }
        true
    }

    pub(super) fn teardown(state: CopyValue<Self>, dom: &VirtualDom) {
        let mut order = HashMap::new();
        collect_preorder_scopes(dom, dom.base_scope().id(), &mut order);
        let mut pending = Vec::new();
        dom.in_scope(ScopeId::ROOT, || {
            let Ok(effects) = state.try_peek() else {
                return;
            };
            for (&token, entry) in &effects.entries {
                if let Some(cleanup) = entry.cleanup.borrow_mut().take() {
                    let rank = order.get(&entry.scope).copied().unwrap_or(usize::MAX);
                    pending.push((rank, token, entry.scope, cleanup));
                }
            }
        });
        pending.sort_unstable_by_key(|&(rank, token, _, _)| (rank, token));
        for (_, _, scope, cleanup) in pending {
            if dom.get_scope(scope).is_some() {
                dom.in_scope(scope, || (cleanup.0)());
            } else {
                (cleanup.0)();
            }
        }
    }
}

fn collect_preorder_scopes(
    dom: &VirtualDom,
    scope_id: ScopeId,
    order: &mut HashMap<ScopeId, usize>,
) {
    let Some(scope) = dom.get_scope(scope_id) else {
        return;
    };
    let rank = order.len();
    order.insert(scope_id, rank);
    if let Some(root) = scope.try_mounted_root_node() {
        walk_vnode_preorder(dom, root, order);
    }
}

fn walk_vnode_preorder(
    dom: &VirtualDom,
    vnode: dioxus_core::dioxus_vdom::MountedVNode<'_>,
    order: &mut HashMap<ScopeId, usize>,
) {
    use dioxus_core::dioxus_vdom::DynamicNode;
    for anchor in vnode.dynamic_anchors() {
        for slot in anchor.nodes() {
            match &*slot {
                DynamicNode::Component(component) => {
                    if let Some(child_scope) = component.mounted_scope_id(slot, vnode, dom) {
                        collect_preorder_scopes(dom, child_scope, order);
                    }
                }
                DynamicNode::Fragment(_) => {
                    for child in vnode.mounted_fragment_children(slot, dom) {
                        walk_vnode_preorder(dom, child, order);
                    }
                }
                DynamicNode::Text(_) => {}
            }
        }
    }
}

#[derive(Clone)]
struct LayoutSlot {
    token: usize,
    cleanup: Rc<RefCell<Option<LayoutCleanup>>>,
    pending: Rc<Cell<Option<usize>>>,
}

/// Run a synchronous layout effect after commit and layout computation.
/// Reactive signal reads inside `callback` schedule synchronous re-runs;
/// returned [`LayoutCleanup`] values run before re-execution and on unmount.
// [spec:dtui:req:ink.runtime.string]
pub fn use_layout_effect<O: LayoutEffectOutput>(mut callback: impl FnMut() -> O + 'static) {
    let mut effects = use_app().layout_effects;
    let slot = use_hook(|| {
        let scope = current_scope_id();
        let (reactive, rx) = ReactiveContext::new();
        let cleanup = Rc::new(RefCell::new(None));
        let token = effects.write().alloc(scope, reactive, rx, cleanup.clone());
        LayoutSlot {
            token,
            cleanup,
            pending: Rc::new(Cell::new(None)),
        }
    });
    if let Ok(mut state) = effects.try_write() {
        state.set_callback(
            slot.token,
            Box::new(move || callback().into_layout_effect()),
        );
    }
    slot.pending.set(Some(generation()));
    let pending = slot.pending.clone();
    let token = slot.token;
    use_after_render(move || {
        let Some(before) = pending.take() else {
            return;
        };
        if generation() > before
            && let Ok(mut state) = effects.try_write()
        {
            state.mark_committed(token);
        }
    });
    let cleanup = slot.cleanup.clone();
    use_drop(move || {
        if let Ok(mut state) = effects.try_write() {
            state.remove(token);
        }
        if let Some(action) = cleanup.borrow_mut().take() {
            (action.0)();
        }
    });
}

/// Render a root component synchronously to a string without touching terminal modes.
/// Panics on render errors or invalid text nesting. Use [`try_render_to_string`] to handle errors.
// [spec:dtui:req:ink.runtime.string]
pub fn render_to_string(app: fn() -> Element, columns: usize) -> String {
    try_render_to_string(app, columns).unwrap_or_else(|error| panic!("{error}"))
}

/// Render a root component synchronously to a string, propagating uncaught render,
/// layout-effect, and inline-nesting errors after full tree teardown.
// [spec:dtui:req:ink.runtime.string]
pub fn try_render_to_string(app: fn() -> Element, columns: usize) -> io::Result<String> {
    render_string_at_depth(VirtualDom::new(app), columns, Depth::detect(Depth::Plain))
}

// [spec:dtui:req:ink.runtime.string]
pub fn try_render_dom_to_string(dom: VirtualDom, columns: usize) -> io::Result<String> {
    render_string_at_depth(dom, columns, Depth::detect(Depth::Plain))
}

// [spec:dtui:req:ink.runtime.string]
pub(crate) fn render_string_at_depth(
    mut dom: VirtualDom,
    columns: usize,
    depth: Depth,
) -> io::Result<String> {
    let (app, focus) = dom.in_scope(ScopeId::ROOT, || {
        (App::headless(), crate::input::FocusManager::headless())
    });
    dom.provide_root_context(app);
    dom.provide_root_context(focus);
    let _stdin = InputStream::headless().install(&dom);
    let result = render_headless_tree(&mut dom, app, columns, depth);
    // Run layout cleanups in React's unmount order before dropping remaining scopes.
    LayoutEffects::teardown(app.layout_effects, &dom);
    drop(dom);
    result
}

fn check_error(dom: &VirtualDom) -> io::Result<()> {
    for scope in [ScopeId::ROOT_ERROR_BOUNDARY, ScopeId::ROOT] {
        if dom.get_scope(scope).is_none() {
            continue;
        }
        if let Some(error) = dom
            .in_scope(scope, try_consume_context::<ErrorContext>)
            .and_then(|ctx| ctx.error())
        {
            return Err(captured_to_io(error));
        }
    }
    Ok(())
}

fn captured_to_io(error: CapturedError) -> io::Error {
    let kind = error
        .downcast_ref::<io::Error>()
        .map_or(io::ErrorKind::Other, io::Error::kind);
    io::Error::new(kind, error.to_string())
}

fn capture_static(
    tree: &TerminalTree,
    columns: usize,
    depth: Depth,
    groups: &mut Vec<NodeId>,
    lengths: &mut HashMap<NodeId, usize>,
    lines: &mut Vec<String>,
) {
    if groups.iter().any(|&id| tree.get(id).is_none()) {
        lines.clear();
        groups.clear();
    }
    let pending = tree.pending(lengths, false);
    if pending.is_empty() {
        return;
    }
    let target = Target::String(depth);
    for &(group, ids) in &pending {
        if !groups.contains(&group) {
            groups.push(group);
        }
        if ids.is_empty() {
            continue;
        }
        let frame = tree.layout_roots(columns, target, Some((group, ids)));
        lines.extend(frame.string_rows());
    }
    tree.commit_items(lengths, &pending, false);
}

fn render_headless_tree(
    dom: &mut VirtualDom,
    mut app: App,
    columns: usize,
    depth: Depth,
) -> io::Result<String> {
    let mut tree = TerminalTree::default();
    let mut box_refs = Attached::default();
    let mut static_groups = Vec::new();
    let mut static_lengths = HashMap::new();
    let mut static_lines = Vec::new();

    dom.rebuild(&mut tree);
    check_error(dom)?;
    // Settle any inner ErrorBoundary fallback dirtied during rebuild without polling tasks.
    dom.mark_dirty(ScopeId::ROOT);
    dom.render_immediate(&mut tree);
    tree.take_dirty();
    check_error(dom)?;

    let target = Target::String(depth);
    let mut live_rows = Vec::new();
    for _ in 0..MAX_LAYOUT_PASSES {
        tree.validate_text(tree.roots(), false, false)?;
        capture_static(
            &tree,
            columns,
            depth,
            &mut static_groups,
            &mut static_lengths,
            &mut static_lines,
        );
        let live = tree.layout_roots(columns, target, None);
        box_refs.commit_measurements(&tree, &live);
        live_rows = live.string_rows();

        let ran = LayoutEffects::flush(app.layout_effects, dom);
        check_error(dom)?;
        if !ran {
            break;
        }

        // Keeping ScopeId::ROOT dirty stops render_immediate from polling async tasks
        // and later use_effect queues while still re-rendering dirty layout-effect scopes.
        dom.mark_dirty(ScopeId::ROOT);
        dom.render_immediate(&mut tree);
        check_error(dom)?;
        let changed = tree.take_dirty();
        let pending = dom.in_scope(ScopeId::ROOT, || {
            app.layout_effects.write().has_pending(dom)
        });
        if !changed && !pending {
            break;
        }
    }

    static_lines.extend(live_rows);
    Ok(static_lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use std::{
        io::Read,
        pin::Pin,
        task::{Context, Poll, Waker},
        time::Duration,
    };

    #[derive(Clone, Default, PartialEq)]
    struct Log(Rc<RefCell<Vec<String>>>);

    impl Log {
        fn push(&self, entry: impl Into<String>) {
            self.0.borrow_mut().push(entry.into());
        }

        fn take(&self) -> Vec<String> {
            self.0.take()
        }
    }

    // [spec:dtui:req:ink.runtime.string/test]
    #[test]
    fn headless_string_handles_static_hooks_effects_and_errors() -> Result<(), String> {
        struct Report {
            static_grow: String,
            static_only: String,
            static_blank: String,
            static_remove: String,
            static_replace: String,
            hooks_output: String,
            hooks_snapshot: Vec<String>,
            layout_vs_effect: String,
            effect_only: String,
            effect_log: Vec<String>,
            render_err: (io::ErrorKind, String),
            render_err_log: Vec<String>,
            layout_err: String,
            layout_err_log: Vec<String>,
            boundary_output: String,
        }

        fn static_grow_app() -> Element {
            let mut items = use_signal(|| vec!["s0"]);
            use_layout_effect(move || {
                if items.peek().len() == 1 {
                    items.set(vec!["s0", "s1"]);
                }
            });
            let list = items.read();
            let count = list.len();
            rsx! {
                column {
                    {use_static_items(&list, |item, index| rsx! { text { key: "{item}", "{index}:{item}" } })}
                    text { "count={count}" }
                }
            }
        }

        fn static_only_app() -> Element {
            use_static_items(
                &["a", "b"],
                |item, _| rsx! { text { key: "{item}", "{item}" } },
            )
        }

        fn static_blank_app() -> Element {
            rsx! {
                column {
                    {use_static_items(&["a"], |item, _| rsx! { text { key: "{item}", "{item}" } })}
                    column { height: 1 }
                }
            }
        }

        fn static_remove_app() -> Element {
            let mut show = use_signal(|| true);
            use_layout_effect(move || show.set(false));
            rsx! {
                column {
                    if show() {
                        {use_static_items(&["gone"], |item, _| rsx! { text { key: "{item}", "{item}" } })}
                    }
                    text { "live" }
                }
            }
        }

        #[component]
        fn KeyedStatic(label: &'static str) -> Element {
            use_static_items(
                &[label],
                |item, _| rsx! { text { key: "{item}", "{item}" } },
            )
        }

        fn static_replace_app() -> Element {
            let mut revision = use_signal(|| 0u8);
            use_layout_effect(move || revision.set(1));
            let current = revision();
            let label = if current == 0 { "g0" } else { "g1" };
            rsx! {
                column {
                    for group in [current] {
                        KeyedStatic { key: "{group}", label }
                    }
                    text { "gen={current}" }
                }
            }
        }

        fn hooks_app(log: Log) -> Element {
            let app = use_app();
            let mut stdin = use_stdin();
            let stdout = use_stdout();
            let stderr = use_stderr();
            let focus = use_focus(FocusOptions::default().id("a").auto_focus(true));
            let manager = use_focus_manager();
            let (win_cols, win_rows) = use_window_size();
            let reader = use_is_screen_reader_enabled();
            let anim = use_animation(Duration::from_millis(50), true);
            let box_ref = use_box_ref();
            let reactive = use_box_metrics(box_ref);
            use_cursor(Some((2, 1)));
            use_input(true, |_| {});
            use_paste(true, |_| {});
            use_stdin_data(|_| {});

            app.exit(Ok(7));
            app.log("silent");
            app.log_error("silent");
            stdout.write("silent");
            stderr.write("silent");
            let raw_ok = stdin.set_raw_mode(true).is_ok() && stdin.set_raw_mode(false).is_ok();
            let mut buf = [0u8; 4];
            let read_len = stdin.read(&mut buf).unwrap();
            let focus_call = manager.focus("a");
            manager.focus_next();
            let mut flush = app.wait_until_render_flush();
            let flush_ready = matches!(
                Pin::new(&mut flush).poll(&mut Context::from_waker(Waker::noop())),
                Poll::Ready(())
            );
            anim.reset();

            let layout_log = log.clone();
            use_layout_effect(move || {
                let measured = measure_element(box_ref);
                layout_log.push(format!(
                    "measured={}x{}:{}:{}",
                    measured.width, measured.height, measured.client_width, measured.client_height
                ));
            });

            log.push(format!(
                "focus={}:{:?}:{focus_call}",
                focus.is_focused,
                manager.focused_id()
            ));
            log.push(format!(
                "stdin={}:{raw_ok}:{read_len}",
                stdin.is_raw_mode_supported()
            ));
            log.push(format!("win={}:{}", win_cols > 0, win_rows > 0));
            log.push(format!("reader={reader}:flush={flush_ready}"));
            log.push(format!(
                "anim={}:{}:{}",
                anim.frame,
                anim.time.as_millis(),
                anim.delta.as_millis()
            ));
            log.push(format!("metrics={}", reactive.is_some()));

            rsx! {
                row { box_ref, width: 10, height: 2, text { "hi" } }
            }
        }

        fn effects_app(log: Log) -> Element {
            let mut phase = use_signal(|| "init");
            let mut later = use_signal(|| "wait");
            let layout_log = log.clone();
            use_layout_effect(move || {
                let current = phase();
                layout_log.push(format!("layout-mount:{current}"));
                if current == "init" {
                    phase.set("layout");
                }
                let clean_log = layout_log.clone();
                LayoutCleanup::from(move || clean_log.push(format!("layout-cleanup:{current}")))
            });
            let effect_log = log.clone();
            use_effect(move || {
                effect_log.push("later-effect");
                spawn(async move {
                    std::future::pending::<()>().await;
                    later.set("spawned");
                });
            });
            let drop_log = log.clone();
            use_drop(move || drop_log.push("drop"));
            rsx! { text { "{phase}/{later}" } }
        }

        fn effect_only_app() -> Element {
            let mut value = use_signal(|| "initial");
            use_effect(move || value.set("effect"));
            rsx! { text { "{value}" } }
        }

        #[component]
        fn RenderSibling(log: Log) -> Element {
            let layout_log = log.clone();
            use_layout_effect(move || {
                layout_log.push("sib-layout");
                let clean_log = layout_log.clone();
                LayoutCleanup::from(move || clean_log.push("sib-layout-clean"))
            });
            use_drop(move || log.push("sib-drop"));
            rsx! { text { "sib" } }
        }

        #[component]
        fn RenderBoom() -> Element {
            Err(io::Error::new(io::ErrorKind::PermissionDenied, "render boom").into())
        }

        fn render_err_app(log: Log) -> Element {
            rsx! {
                column {
                    RenderSibling { log }
                    RenderBoom {}
                }
            }
        }

        #[component]
        fn LayoutPeer(name: &'static str, log: Log) -> Element {
            let mount_log = log.clone();
            use_layout_effect(move || {
                mount_log.push(format!("{name}-mount"));
                let clean_log = mount_log.clone();
                LayoutCleanup::from(move || clean_log.push(format!("{name}-clean")))
            });
            rsx! { text { "{name}" } }
        }

        #[component]
        fn LayoutBoom(log: Log) -> Element {
            use_layout_effect(move || -> io::Result<()> {
                log.push("boom-mount");
                Err(io::Error::other("layout boom"))
            });
            rsx! { text { "boom" } }
        }

        fn layout_err_app(log: Log) -> Element {
            rsx! {
                column {
                    LayoutPeer { name: "first", log: log.clone() }
                    LayoutBoom { log: log.clone() }
                    LayoutPeer { name: "third", log }
                }
            }
        }

        fn boundary_app() -> Element {
            rsx! {
                ErrorBoundary {
                    handle_error: |_| rsx! { text { "caught" } },
                    RenderBoom {}
                }
            }
        }

        fn exercise() -> Report {
            let hooks_log = Log::default();
            let hooks_output = try_render_dom_to_string(
                VirtualDom::new_with_props(hooks_app, hooks_log.clone()),
                30,
            )
            .unwrap();

            let effect_log = Log::default();
            let layout_vs_effect = try_render_dom_to_string(
                VirtualDom::new_with_props(effects_app, effect_log.clone()),
                20,
            )
            .unwrap();

            let render_err_log = Log::default();
            let render_err = try_render_dom_to_string(
                VirtualDom::new_with_props(render_err_app, render_err_log.clone()),
                20,
            )
            .unwrap_err();

            let layout_err_log = Log::default();
            let layout_err = try_render_dom_to_string(
                VirtualDom::new_with_props(layout_err_app, layout_err_log.clone()),
                20,
            )
            .unwrap_err();

            Report {
                static_grow: render_to_string(static_grow_app, 20),
                static_only: render_to_string(static_only_app, 20),
                static_blank: render_to_string(static_blank_app, 20),
                static_remove: render_to_string(static_remove_app, 20),
                static_replace: render_to_string(static_replace_app, 20),
                hooks_output,
                hooks_snapshot: hooks_log.take(),
                layout_vs_effect,
                effect_only: render_to_string(effect_only_app, 20),
                effect_log: effect_log.take(),
                render_err: (render_err.kind(), render_err.to_string()),
                render_err_log: render_err_log.take(),
                layout_err: layout_err.to_string(),
                layout_err_log: layout_err_log.take(),
                boundary_output: render_to_string(boundary_app, 20),
            }
        }

        fn verify(
            Report {
                static_grow,
                static_only,
                static_blank,
                static_remove,
                static_replace,
                hooks_output,
                hooks_snapshot,
                layout_vs_effect,
                effect_only,
                effect_log,
                render_err,
                render_err_log,
                layout_err,
                layout_err_log,
                boundary_output,
            }: Report,
        ) -> Result<(), String> {
            if static_grow != "0:s0\n1:s1\ncount=2"
                || static_only != "a\nb"
                || static_blank != "a\n"
                || static_remove != "live"
                || static_replace != "g1\ngen=1"
            {
                return Err(format!(
                    "static mismatch: {static_grow:?} {static_only:?} {static_blank:?} {static_remove:?} {static_replace:?}"
                ));
            }
            let expected_hooks = [
                "focus=false:None:false",
                "stdin=false:true:0",
                "win=true:true",
                "reader=false:flush=true",
                "anim=0:0:0",
                "metrics=false",
                "measured=10x2:10:2",
            ];
            if hooks_output != "hi\n" || hooks_snapshot != expected_hooks {
                return Err(format!(
                    "hooks mismatch: {hooks_output:?} {hooks_snapshot:?}"
                ));
            }
            if layout_vs_effect != "layout/wait" || effect_only != "initial" {
                return Err(format!(
                    "effects output mismatch: {layout_vs_effect:?} {effect_only:?}"
                ));
            }
            let expected_effect_log = [
                "layout-mount:init",
                "layout-cleanup:init",
                "layout-mount:layout",
                "layout-cleanup:layout",
                "drop",
            ];
            if effect_log != expected_effect_log {
                return Err(format!("effect log mismatch: {effect_log:?}"));
            }
            if render_err != (io::ErrorKind::PermissionDenied, "render boom".to_owned())
                || render_err_log != ["sib-drop"]
            {
                return Err(format!(
                    "render error mismatch: {render_err:?} {render_err_log:?}"
                ));
            }
            if layout_err != "layout boom"
                || layout_err_log
                    != [
                        "first-mount",
                        "boom-mount",
                        "third-mount",
                        "first-clean",
                        "third-clean",
                    ]
            {
                return Err(format!(
                    "layout error mismatch: {layout_err:?} {layout_err_log:?}"
                ));
            }
            if boundary_output != "caught" {
                return Err(format!("error boundary mismatch: {boundary_output:?}"));
            }
            Ok(())
        }

        verify(exercise())
    }
}
