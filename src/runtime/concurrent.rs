use super::{Renderer, Update, use_app};
use dioxus_core::prelude::*;
use std::{
    collections::HashMap,
    future::Future,
    io::{self, Write},
    pin::Pin,
    task::{Context, Waker},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Phase {
    #[default]
    Urgent,
    Deferred,
}

enum PendingTransition {
    Sync {
        id: Option<usize>,
        update: Box<dyn FnOnce()>,
    },
    Async {
        id: Option<usize>,
        future: Pin<Box<dyn Future<Output = ()>>>,
    },
}

#[derive(Default)]
pub(super) struct Concurrent {
    mounted: bool,
    phase: Phase,
    next_token: usize,
    deferred: Vec<(usize, Box<dyn FnOnce()>)>,
    transitions: Vec<PendingTransition>,
    pending_counts: HashMap<usize, (usize, Signal<bool>)>,
}

impl Concurrent {
    pub(super) fn is_mounted(&self) -> bool {
        self.mounted
    }

    pub(super) fn take_mount(&mut self) -> bool {
        if self.mounted {
            false
        } else {
            self.mounted = true;
            true
        }
    }

    pub(super) fn has_pending(&self) -> bool {
        !self.mounted || !self.deferred.is_empty() || !self.transitions.is_empty()
    }

    pub(super) fn has_active_transitions(&self) -> bool {
        !self.pending_counts.is_empty()
    }

    fn is_deferred_pass(&self) -> bool {
        self.phase == Phase::Deferred
    }

    fn alloc_token(&mut self) -> usize {
        let token = self.next_token;
        self.next_token += 1;
        token
    }

    fn schedule_deferred(&mut self, token: usize, apply: Box<dyn FnOnce()>) {
        if let Some(entry) = self.deferred.iter_mut().find(|(id, _)| *id == token) {
            entry.1 = apply;
        } else {
            self.deferred.push((token, apply));
        }
    }

    fn cancel_deferred(&mut self, token: usize) {
        self.deferred.retain(|(id, _)| *id != token);
    }

    fn track_pending(&mut self, id: usize, mut signal: Signal<bool>) {
        let entry = self.pending_counts.entry(id).or_insert((0, signal));
        entry.0 += 1;
        entry.1 = signal;
        if let Ok(mut pending) = signal.try_write()
            && !*pending
        {
            *pending = true;
        }
    }

    fn finish_transition(&mut self, id: usize) {
        let Some((count, mut signal)) = self.pending_counts.get_mut(&id).copied() else {
            return;
        };
        if count <= 1 {
            self.pending_counts.remove(&id);
            if let Ok(mut pending) = signal.try_write()
                && *pending
            {
                *pending = false;
            }
        } else if let Some(entry) = self.pending_counts.get_mut(&id) {
            entry.0 -= 1;
        }
    }

    fn drop_transition(&mut self, id: usize) {
        self.pending_counts.remove(&id);
    }

    fn enqueue_sync(&mut self, tracker: Option<(usize, Signal<bool>)>, update: Box<dyn FnOnce()>) {
        let id = tracker.map(|(id, signal)| {
            self.track_pending(id, signal);
            id
        });
        self.transitions
            .push(PendingTransition::Sync { id, update });
    }

    fn enqueue_async(
        &mut self,
        tracker: Option<(usize, Signal<bool>)>,
        future: Pin<Box<dyn Future<Output = ()>>>,
    ) {
        let id = tracker.map(|(id, signal)| {
            self.track_pending(id, signal);
            id
        });
        self.transitions
            .push(PendingTransition::Async { id, future });
    }

    fn take_work(&mut self) -> (Vec<Box<dyn FnOnce()>>, Vec<PendingTransition>) {
        let deferred = self.deferred.drain(..).map(|(_, apply)| apply).collect();
        let transitions = std::mem::take(&mut self.transitions);
        (deferred, transitions)
    }
}

struct PhaseGuard {
    concurrent: CopyValue<Concurrent>,
    previous: Phase,
}

impl PhaseGuard {
    fn enter(mut concurrent: CopyValue<Concurrent>, phase: Phase) -> Self {
        let previous = concurrent.peek().phase;
        concurrent.write().phase = phase;
        Self {
            concurrent,
            previous,
        }
    }
}

impl Drop for PhaseGuard {
    fn drop(&mut self) {
        if let Ok(mut state) = self.concurrent.try_write() {
            state.phase = self.previous;
        }
    }
}

// [spec:dtui:req:ink.runtime.concurrent]
#[derive(Clone, Copy)]
pub struct Transition {
    id: usize,
    pending: Signal<bool>,
    concurrent: CopyValue<Concurrent>,
}

impl Transition {
    pub fn is_pending(self) -> bool {
        *self.pending.read()
    }

    // [spec:dtui:req:ink.runtime.concurrent]
    pub fn start(mut self, update: impl FnOnce() + 'static) {
        if let Ok(mut state) = self.concurrent.try_write() {
            state.enqueue_sync(Some((self.id, self.pending)), Box::new(update));
        }
    }

    /// Keeps `is_pending` true across awaits until the future finishes.
    // [spec:dtui:req:ink.runtime.concurrent]
    pub fn start_async(mut self, future: impl Future<Output = ()> + 'static) {
        if let Ok(mut state) = self.concurrent.try_write() {
            state.enqueue_async(Some((self.id, self.pending)), Box::pin(future));
        }
    }
}

// [spec:dtui:req:ink.runtime.concurrent]
pub fn use_transition() -> (bool, Transition) {
    let mut concurrent = use_app().concurrent;
    let id = use_hook(|| concurrent.write().alloc_token());
    let pending = use_signal(|| false);
    use_drop(move || {
        if let Ok(mut state) = concurrent.try_write() {
            state.drop_transition(id);
        }
    });
    let transition = Transition {
        id,
        pending,
        concurrent,
    };
    (transition.is_pending(), transition)
}

/// Runs `update` immediately if called outside a mounted `App` context.
// [spec:dtui:req:ink.runtime.concurrent]
pub fn start_transition(update: impl FnOnce() + 'static) {
    if let Some(mut app) = try_consume_context::<super::App>()
        && let Ok(mut state) = app.concurrent.try_write()
    {
        state.enqueue_sync(None, Box::new(update));
    } else {
        update();
    }
}

struct DeferredSlot<T: 'static> {
    committed: CopyValue<T>,
    target: CopyValue<T>,
    version: Signal<u64>,
    token: usize,
}

impl<T: 'static> Clone for DeferredSlot<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for DeferredSlot<T> {}

/// Emits `initial` on mount when supplied, then catches up to `value` on the deferred pass.
// [spec:dtui:req:ink.runtime.concurrent]
pub fn use_deferred_value<T: PartialEq + Clone + 'static>(
    value: T,
    initial: impl Into<Option<T>>,
) -> T {
    let mut concurrent = use_app().concurrent;
    let slot = use_hook(|| {
        let token = concurrent.write().alloc_token();
        let initial = initial.into().unwrap_or_else(|| value.clone());
        DeferredSlot {
            committed: CopyValue::new(initial),
            target: CopyValue::new(value.clone()),
            version: Signal::new(0),
            token,
        }
    });
    use_drop(move || {
        if let Ok(mut state) = concurrent.try_write() {
            state.cancel_deferred(slot.token);
        }
    });

    let _ = slot.version.read();
    let current = slot.committed.read().clone();
    let mut target = slot.target;
    if current == value {
        *target.write() = value;
        concurrent.write().cancel_deferred(slot.token);
        return current;
    }
    if concurrent.peek().is_deferred_pass() {
        let mut committed = slot.committed;
        *committed.write() = value.clone();
        *target.write() = value.clone();
        concurrent.write().cancel_deferred(slot.token);
        return value;
    }
    *target.write() = value;
    let mut committed = slot.committed;
    let mut version = slot.version;
    concurrent.write().schedule_deferred(
        slot.token,
        Box::new(move || {
            let Ok(next) = target.try_peek() else {
                return;
            };
            let next = next.clone();
            let Ok(mut current) = committed.try_write() else {
                return;
            };
            if *current != next {
                *current = next;
                drop(current);
                if let Ok(mut generation) = version.try_write() {
                    *generation = generation.wrapping_add(1);
                }
            }
        }),
    );
    current
}

impl<W: Write> Renderer<W> {
    pub(super) fn mount_tree(&mut self) -> io::Result<()> {
        if self.app.concurrent.write().take_mount() {
            let _guard = PhaseGuard::enter(self.app.concurrent, Phase::Urgent);
            self.dom.rebuild(&mut self.tree);
            crate::input::finish_commit(&self.dom);
            self.update(Update::Flush)?;
        }
        Ok(())
    }

    pub fn has_pending_concurrent_work(&self) -> bool {
        self.app.concurrent.read().has_pending()
    }

    /// Advances one concurrent turn (initial mount, deferred values, transitions, or woken tasks).
    // [spec:dtui:req:ink.runtime.concurrent]
    pub fn step_concurrent(&mut self) -> io::Result<bool> {
        if self.exit.is_started() {
            return Ok(false);
        }
        if !self.app.concurrent.peek().is_mounted() {
            self.mount_tree()?;
            return Ok(true);
        }
        let has_queued = self.app.concurrent.peek().has_pending();
        let dom_ready = std::pin::pin!(self.dom.wait_for_work())
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_ready();
        if !has_queued && !dom_ready {
            return Ok(false);
        }
        let _guard = PhaseGuard::enter(self.app.concurrent, Phase::Deferred);
        let (deferred, transitions) = self.app.concurrent.write().take_work();
        let mut concurrent = self.app.concurrent;
        self.dom.in_scope(ScopeId::ROOT, || {
            for apply in deferred {
                apply();
            }
            for item in transitions {
                match item {
                    PendingTransition::Sync { id, update } => {
                        update();
                        if let Some(id) = id
                            && let Ok(mut state) = concurrent.try_write()
                        {
                            state.finish_transition(id);
                        }
                    }
                    PendingTransition::Async { id, future } => {
                        spawn(async move {
                            future.await;
                            if let Some(id) = id
                                && let Ok(mut state) = concurrent.try_write()
                            {
                                state.finish_transition(id);
                            }
                        });
                    }
                }
            }
        });
        self.update(Update::Concurrent)?;
        Ok(true)
    }

    /// Runs `step_concurrent` until no runnable work remains, then flushes any throttled frame.
    // [spec:dtui:req:ink.runtime.concurrent]
    pub fn flush_concurrent(&mut self) -> io::Result<()> {
        while self.step_concurrent()? {}
        if self.frames.pending {
            self.render()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use std::{cell::RefCell, rc::Rc, task::Poll};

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
    struct Trace(Rc<RefCell<Vec<String>>>);

    impl Write for Trace {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.0
                .borrow_mut()
                .push(String::from_utf8_lossy(data).replace('\n', "|"));
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[component]
    fn AsyncDetail(show: bool) -> Element {
        let gate = consume_context::<Gate>();
        let mut ready = use_signal(|| false);
        if show && !ready() {
            suspend(spawn(async move {
                gate.wait().await;
                ready.set(true);
            }))?;
        }
        let status = if show { "detail:ready" } else { "detail:off" };
        rsx! { text { "{status}" } }
    }

    fn scene() -> Element {
        let mut typed = use_signal(String::new);
        let mut tab = use_signal(|| "home");
        let mut show_detail = use_signal(|| false);
        let (pending, transition) = use_transition();
        let deferred = use_deferred_value(typed(), None);
        let label = use_deferred_value("live", "init");
        let trans_gate = consume_context::<(Gate, Gate)>().0;
        use_input(true, move |key| match key.code {
            KeyCode::Char('T') => {
                let gate = trans_gate.clone();
                transition.start_async(async move {
                    gate.wait().await;
                    tab.set("reports");
                });
            }
            KeyCode::Char('N') => transition.start(move || tab.set("summary")),
            KeyCode::Char('S') => show_detail.set(true),
            KeyCode::Char(ch) => typed.write().push(ch),
            _ => {}
        });
        rsx! {
            column {
                text { "in={typed} def={deferred} lbl={label} pend={pending} tab={tab}" }
                SuspenseBoundary {
                    fallback: |_| rsx! { text { "detail:loading" } },
                    AsyncDetail { show: show_detail() }
                }
            }
        }
    }

    // [spec:dtui:req:ink.runtime.concurrent/test]
    #[test]
    fn urgent_input_interrupts_transitions_and_deferred_updates() -> Result<(), String> {
        struct Run {
            concurrent: bool,
            immediate: Vec<String>,
            mount: Vec<String>,
            interrupted: Vec<String>,
            resolved: Vec<String>,
            suspense: Vec<String>,
        }

        fn drive(concurrent: bool) -> Run {
            let frames = Rc::new(RefCell::new(Vec::new()));
            let trans_gate = Gate::default();
            let detail_gate = Gate::default();
            let dom = VirtualDom::new(scene);
            dom.provide_root_context((trans_gate.clone(), detail_gate.clone()));
            dom.provide_root_context(detail_gate.clone());
            let options = Options {
                columns: 60,
                rows: 10,
                interactive: true,
                debug: true,
                concurrent,
                ..Options::default()
            };
            let mut renderer = Renderer::mount(dom, Trace(frames.clone()), options).unwrap();
            let immediate = frames.take();
            renderer.flush_concurrent().unwrap();
            let mount = frames.take();

            renderer
                .input(Input::Key(Key::press(KeyCode::Char('N'))))
                .unwrap();
            renderer
                .input(Input::Key(Key::press(KeyCode::Char('x'))))
                .unwrap();
            renderer.flush_concurrent().unwrap();
            let interrupted = frames.take();

            renderer
                .input(Input::Key(Key::press(KeyCode::Char('T'))))
                .unwrap();
            renderer.flush_concurrent().unwrap();
            renderer
                .input(Input::Key(Key::press(KeyCode::Char('a'))))
                .unwrap();
            renderer.flush_concurrent().unwrap();
            trans_gate.resolve();
            renderer.flush_concurrent().unwrap();
            let resolved = frames.take();

            renderer
                .input(Input::Key(Key::press(KeyCode::Char('S'))))
                .unwrap();
            renderer
                .input(Input::Key(Key::press(KeyCode::Char('b'))))
                .unwrap();
            renderer.flush_concurrent().unwrap();
            detail_gate.resolve();
            renderer.flush_concurrent().unwrap();
            let suspense = frames.take();
            renderer.unmount().unwrap();

            Run {
                concurrent,
                immediate,
                mount,
                interrupted,
                resolved,
                suspense,
            }
        }

        fn check(
            Run {
                concurrent,
                immediate,
                mount,
                interrupted,
                resolved,
                suspense,
            }: Run,
        ) -> Result<(), String> {
            let (expected_immediate, expected_mount): (&[&str], &[&str]) = if concurrent {
                (
                    &[],
                    &[
                        "in= def= lbl=init pend=false tab=home|detail:off",
                        "in= def= lbl=live pend=false tab=home|detail:off",
                    ],
                )
            } else {
                (
                    &["in= def= lbl=init pend=false tab=home|detail:off"],
                    &["in= def= lbl=live pend=false tab=home|detail:off"],
                )
            };
            if immediate != expected_immediate || mount != expected_mount {
                return Err(format!(
                    "concurrent={concurrent} mount {immediate:?} / {mount:?}"
                ));
            }
            if interrupted
                != [
                    "in= def= lbl=live pend=true tab=home|detail:off",
                    "in=x def= lbl=live pend=true tab=home|detail:off",
                    "in=x def=x lbl=live pend=false tab=summary|detail:off",
                ]
            {
                return Err(format!(
                    "concurrent={concurrent} interrupted {interrupted:?}"
                ));
            }
            if resolved
                != [
                    "in=x def=x lbl=live pend=true tab=summary|detail:off",
                    "in=xa def=x lbl=live pend=true tab=summary|detail:off",
                    "in=xa def=xa lbl=live pend=true tab=summary|detail:off",
                    "in=xa def=xa lbl=live pend=false tab=reports|detail:off",
                ]
            {
                return Err(format!("concurrent={concurrent} resolved {resolved:?}"));
            }
            if suspense
                != [
                    "in=xa def=xa lbl=live pend=false tab=reports|detail:loading",
                    "in=xab def=xa lbl=live pend=false tab=reports|detail:loading",
                    "in=xab def=xab lbl=live pend=false tab=reports|detail:loading",
                    "in=xab def=xab lbl=live pend=false tab=reports|detail:ready",
                ]
            {
                return Err(format!("concurrent={concurrent} suspense {suspense:?}"));
            }
            Ok(())
        }

        for concurrent in [false, true] {
            check(drive(concurrent))?;
        }
        Ok(())
    }

    #[test]
    fn deferred_values_coalesce_revert_and_follow_transitions() {
        fn app() -> Element {
            let mut query = use_signal(|| "a".to_owned());
            let (pending, transition) = use_transition();
            let deferred = use_deferred_value(query(), None);
            use_input(true, move |key| match key.code {
                KeyCode::Char('t') => transition.start(move || query.set("trans".into())),
                KeyCode::Char('r') => query.set("a".into()),
                KeyCode::Char(ch) => query.write().push(ch),
                _ => {}
            });
            rsx! { text { "q={query} d={deferred} p={pending}" } }
        }

        let frames = Rc::new(RefCell::new(Vec::new()));
        let options = Options {
            columns: 40,
            rows: 4,
            interactive: true,
            debug: true,
            ..Options::default()
        };
        let mut renderer =
            Renderer::mount(VirtualDom::new(app), Trace(frames.clone()), options).unwrap();
        assert_eq!(frames.take(), ["q=a d=a p=false"]);

        renderer
            .input(Input::Key(Key::press(KeyCode::Char('1'))))
            .unwrap();
        renderer
            .input(Input::Key(Key::press(KeyCode::Char('r'))))
            .unwrap();
        assert!(!renderer.has_pending_concurrent_work());
        assert_eq!(frames.take(), ["q=a1 d=a p=false", "q=a d=a p=false"]);

        renderer
            .input(Input::Key(Key::press(KeyCode::Char('1'))))
            .unwrap();
        renderer
            .input(Input::Key(Key::press(KeyCode::Char('2'))))
            .unwrap();
        renderer.flush_concurrent().unwrap();
        assert_eq!(
            frames.take(),
            [
                "q=a1 d=a p=false",
                "q=a12 d=a p=false",
                "q=a12 d=a12 p=false"
            ]
        );

        renderer
            .input(Input::Key(Key::press(KeyCode::Char('t'))))
            .unwrap();
        renderer.flush_concurrent().unwrap();
        assert_eq!(
            frames.take(),
            ["q=a12 d=a12 p=true", "q=trans d=trans p=false"]
        );
        renderer.unmount().unwrap();
    }

    #[test]
    fn standalone_transition_and_unflushed_concurrent_unmount() {
        fn app() -> Element {
            let mut value = use_signal(|| 0);
            use_input(true, move |_| start_transition(move || value.set(1)));
            rsx! { text { "v={value}" } }
        }

        let options = Options {
            concurrent: true,
            interactive: true,
            debug: true,
            ..Options::default()
        };
        let frames = Rc::new(RefCell::new(Vec::new()));
        let renderer =
            Renderer::mount(VirtualDom::new(app), Trace(frames.clone()), options).unwrap();
        assert!(renderer.has_pending_concurrent_work());
        assert!(frames.borrow().is_empty());
        assert_eq!(renderer.unmount().unwrap(), 0);

        let frames = Rc::new(RefCell::new(Vec::new()));
        let mut renderer = Renderer::mount(
            VirtualDom::new(app),
            Trace(frames.clone()),
            Options {
                interactive: true,
                debug: true,
                ..Options::default()
            },
        )
        .unwrap();
        frames.borrow_mut().clear();
        renderer
            .input(Input::Key(Key::press(KeyCode::Enter)))
            .unwrap();
        assert!(renderer.has_pending_concurrent_work());
        renderer.flush_concurrent().unwrap();
        assert_eq!(frames.take(), ["v=1"]);
        renderer.unmount().unwrap();
    }
}
