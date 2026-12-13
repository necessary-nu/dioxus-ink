use super::{RenderFlush, Renderer, Update};
use dioxus_core::prelude::ReadableExt;
use std::io::{self, Write};

impl<W: Write> Renderer<W> {
    /// Register a host flush barrier that settles after the corresponding commit and
    /// writer acknowledgement, or after exit settlement if unmounting or already exited.
    // [spec:dtui:req:ink.runtime.pending]
    pub fn render_flush_waiter(&self) -> RenderFlush {
        self.flush.register()
    }

    // [spec:dtui:req:ink.runtime.pending]
    pub(super) fn wait_until_concurrent_render_flush(&mut self) -> io::Result<()> {
        if self.exit.is_started() {
            return self.complete_shutdown().map(|_| ());
        }
        if self.exited() {
            self.start_teardown();
            return self.complete_shutdown().map(|_| ());
        }
        if self.output.options.concurrent {
            if !self.app.concurrent.peek().is_mounted() {
                self.mount_tree()?;
                if self.exit.is_started() {
                    return self.complete_shutdown().map(|_| ());
                }
                if self.exited() {
                    self.start_teardown();
                    return self.complete_shutdown().map(|_| ());
                }
            }
            if self.has_pending_concurrent_work() || self.has_dirty_dom() {
                self.step_concurrent()?;
                if self.exit.is_started() {
                    return self.complete_shutdown().map(|_| ());
                }
                if self.exited() {
                    self.start_teardown();
                    return self.complete_shutdown().map(|_| ());
                }
            }
        }
        self.settle_flush(Update::Scheduled, false, true, true)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::strip_ansi;
    use crate::{
        prelude::*,
        runtime::{App, FrameOptions},
    };
    use std::{
        cell::{Cell, RefCell},
        future::Future,
        io::{self, Write},
        pin::Pin,
        rc::Rc,
        sync::{Arc, Mutex},
        task::{Context, Poll, Wake, Waker},
        time::Duration,
    };

    #[derive(Clone, Default)]
    struct Blocker {
        open: Rc<Cell<bool>>,
        waker: Rc<RefCell<Option<Waker>>>,
    }

    impl PartialEq for Blocker {
        fn eq(&self, other: &Self) -> bool {
            Rc::ptr_eq(&self.open, &other.open)
        }
    }

    impl Blocker {
        fn open(&self) {
            self.open.set(true);
            if let Some(waker) = self.waker.borrow_mut().take() {
                waker.wake();
            }
        }

        async fn wait(&self) {
            std::future::poll_fn(|cx| {
                if self.open.get() {
                    Poll::Ready(())
                } else {
                    *self.waker.borrow_mut() = Some(cx.waker().clone());
                    Poll::Pending
                }
            })
            .await;
        }
    }

    #[derive(Clone, Default)]
    struct SlowWriter {
        events: Rc<RefCell<Vec<String>>>,
        bytes: Rc<RefCell<Vec<u8>>>,
        hold: Rc<Cell<bool>>,
        pending: Rc<Cell<bool>>,
        fail: Rc<Cell<bool>>,
    }

    impl SlowWriter {
        fn record(&self, event: impl Into<String>) {
            self.events.borrow_mut().push(event.into());
        }
    }

    impl Write for SlowWriter {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            if self.fail.get() {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed"));
            }
            self.bytes.borrow_mut().extend_from_slice(data);
            if data.windows(6).any(|window| window == b"\x1b[?25h") {
                self.record("W_SHOW");
                if self.hold.get() {
                    self.pending.set(true);
                }
            }
            let text = strip_ansi(&String::from_utf8_lossy(data));
            let text = text.trim();
            if !text.is_empty() {
                self.record(format!("W:{text}"));
                if self.hold.get() {
                    self.pending.set(true);
                }
            }
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            if self.fail.get() {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed"));
            }
            if self.pending.get() {
                if self.hold.get() {
                    return Err(io::ErrorKind::WouldBlock.into());
                }
                self.pending.set(false);
                self.record("A");
            }
            Ok(())
        }
    }

    struct NamedWaker {
        label: &'static str,
        log: Arc<Mutex<Vec<&'static str>>>,
    }

    impl Wake for NamedWaker {
        fn wake(self: Arc<Self>) {
            self.log.lock().unwrap().push(self.label);
        }

        fn wake_by_ref(self: &Arc<Self>) {
            self.log.lock().unwrap().push(self.label);
        }
    }

    fn named_waker(label: &'static str, log: &Arc<Mutex<Vec<&'static str>>>) -> Waker {
        Waker::from(Arc::new(NamedWaker {
            label,
            log: log.clone(),
        }))
    }

    fn poll_with<F: Future + Unpin>(future: &mut F, waker: &Waker) -> Poll<F::Output> {
        let mut cx = Context::from_waker(waker);
        Pin::new(future).poll(&mut cx)
    }

    #[derive(Props, Clone)]
    struct SuspendedProps {
        active: bool,
        blocker: Blocker,
        app_slot: Rc<Cell<Option<App>>>,
        cleanup_flush: Rc<RefCell<Option<RenderFlush>>>,
        events: Rc<RefCell<Vec<String>>>,
    }

    impl PartialEq for SuspendedProps {
        fn eq(&self, other: &Self) -> bool {
            self.active == other.active
                && self.blocker == other.blocker
                && Rc::ptr_eq(&self.app_slot, &other.app_slot)
                && Rc::ptr_eq(&self.cleanup_flush, &other.cleanup_flush)
                && Rc::ptr_eq(&self.events, &other.events)
        }
    }

    #[component]
    fn Detail(active: bool, blocker: Blocker) -> Element {
        let mut ready = use_signal(|| false);
        if active && !ready() {
            suspend(spawn(async move {
                blocker.wait().await;
                ready.set(true);
            }))?;
        }
        let label = if active { "ready" } else { "idle" };
        rsx! { text { "{label}" } }
    }

    #[component]
    fn SuspendedScene(props: SuspendedProps) -> Element {
        let app = use_app();
        props.app_slot.set(Some(app));
        let cleanup_flush = props.cleanup_flush.clone();
        let events = props.events.clone();
        use_drop(move || {
            events.borrow_mut().push("CLEANUP".into());
            *cleanup_flush.borrow_mut() = Some(app.wait_until_render_flush());
        });
        rsx! {
            SuspenseBoundary {
                fallback: |_| rsx! { text { "loading" } },
                Detail { active: props.active, blocker: props.blocker }
            }
        }
    }

    #[derive(Clone, Copy)]
    enum Case {
        SuspendedCommit,
        SuspendedUnmount,
        UnmountBeforeMount,
        ErrorExit,
        BrokenWriter,
    }

    struct Outcome {
        case: Case,
        pending_before_trigger: bool,
        pending_before_ack: bool,
        exit_before_flushes: bool,
        all_settled: bool,
        post_exit_immediate: bool,
        exit_kind: String,
        events: Vec<String>,
    }

    struct Harness {
        writer: SlowWriter,
        blocker: Blocker,
        app_slot: Rc<Cell<Option<App>>>,
        cleanup_flush: Rc<RefCell<Option<RenderFlush>>>,
        wakes: Arc<Mutex<Vec<&'static str>>>,
    }

    impl Harness {
        fn mount() -> (Self, Renderer<SlowWriter>) {
            let writer = SlowWriter::default();
            let on_render_events = writer.events.clone();
            let config: FrameOptions = Options {
                columns: 40,
                rows: 10,
                interactive: true,
                stdout_is_tty: true,
                screen_reader: false,
                concurrent: true,
                max_fps: 1,
                ..Options::default()
            }
            .with_on_render(move |_| on_render_events.borrow_mut().push("C".into()))
            .with_clock(|| Duration::ZERO);

            let harness = Self {
                writer: writer.clone(),
                blocker: Blocker::default(),
                app_slot: Rc::new(Cell::new(None)),
                cleanup_flush: Rc::new(RefCell::new(None)),
                wakes: Arc::new(Mutex::new(Vec::new())),
            };
            let renderer = Renderer::mount_root(
                Root::with_props(SuspendedScene, harness.props(false)),
                writer,
                config,
            )
            .unwrap();
            (harness, renderer)
        }

        fn props(&self, active: bool) -> SuspendedProps {
            SuspendedProps {
                active,
                blocker: self.blocker.clone(),
                app_slot: self.app_slot.clone(),
                cleanup_flush: self.cleanup_flush.clone(),
                events: self.writer.events.clone(),
            }
        }
    }

    fn classify_exit(poll: Poll<ExitResult>) -> String {
        match poll {
            Poll::Ready(ExitResult::Empty) => "empty".into(),
            Poll::Ready(ExitResult::Error(err)) => format!("err:{err}"),
            other => format!("{other:?}"),
        }
    }

    fn run_unmount_before_mount() -> Outcome {
        let (h, mut renderer) = Harness::mount();
        let mut exit_waiter = renderer.exit_waiter();
        let mut f_before = renderer.render_flush_waiter();
        let pending_before_trigger = poll_with(&mut f_before, &named_waker("F_BEFORE", &h.wakes))
            .is_pending()
            && poll_with(&mut exit_waiter, &named_waker("EXIT", &h.wakes)).is_pending();
        h.writer.hold.set(true);
        renderer.begin_unmount().unwrap();
        let mut f_during = renderer.render_flush_waiter();
        let pending_before_ack = renderer.wait_until_render_flush().unwrap_err().kind()
            == io::ErrorKind::WouldBlock
            && poll_with(&mut f_during, &named_waker("F_DURING", &h.wakes)).is_pending()
            && !f_before.is_settled()
            && !exit_waiter.is_settled();
        h.writer.record("BEFORE_ACK");
        h.writer.hold.set(false);
        renderer.wait_until_render_flush().unwrap();
        let exit_kind = classify_exit(poll_with(&mut exit_waiter, &Waker::noop()));
        let all_settled = poll_with(&mut f_before, &Waker::noop()).is_ready()
            && poll_with(&mut f_during, &Waker::noop()).is_ready();
        let mut f_after = renderer.render_flush_waiter();
        let post_exit_immediate = renderer.wait_until_render_flush().is_ok()
            && poll_with(&mut f_after, &Waker::noop()).is_ready();
        let order = h.wakes.lock().unwrap().clone();
        let exit_before_flushes = order.first() == Some(&"EXIT")
            && order.contains(&"F_BEFORE")
            && order.contains(&"F_DURING");
        let events = h.writer.events.borrow().clone();
        let _ = renderer.unmount();
        Outcome {
            case: Case::UnmountBeforeMount,
            pending_before_trigger,
            pending_before_ack,
            exit_before_flushes,
            all_settled,
            post_exit_immediate,
            exit_kind,
            events,
        }
    }

    fn run_suspended_commit() -> Outcome {
        let (h, mut renderer) = Harness::mount();
        renderer.wait_until_render_flush().unwrap();
        let app = h.app_slot.take().unwrap();
        h.writer.events.borrow_mut().clear();

        let mut f_before = renderer.render_flush_waiter();
        let mut f_app = app.wait_until_render_flush();
        renderer
            .rerender(Root::with_props(SuspendedScene, h.props(true)))
            .unwrap();
        let mut f_after = renderer.render_flush_waiter();
        let pending_before_trigger = poll_with(&mut f_before, &named_waker("F_BEFORE", &h.wakes))
            .is_pending()
            && poll_with(&mut f_app, &named_waker("F_APP", &h.wakes)).is_pending()
            && poll_with(&mut f_after, &named_waker("F_AFTER", &h.wakes)).is_pending()
            && renderer.has_pending_concurrent_work();
        h.writer.record("BEFORE_COMMIT");
        h.writer.hold.set(true);
        let pending_before_ack = renderer.wait_until_render_flush().unwrap_err().kind()
            == io::ErrorKind::WouldBlock
            && !f_before.is_settled()
            && !f_app.is_settled()
            && !f_after.is_settled();
        h.writer.record("BEFORE_ACK");
        h.writer.hold.set(false);
        renderer.wait_until_render_flush().unwrap();
        let all_settled = poll_with(&mut f_before, &Waker::noop()).is_ready()
            && poll_with(&mut f_app, &Waker::noop()).is_ready()
            && poll_with(&mut f_after, &Waker::noop()).is_ready();
        let mut f_resolved = renderer.render_flush_waiter();
        h.blocker.open();
        renderer.wait_until_render_flush().unwrap();
        let post_exit_immediate = poll_with(&mut f_resolved, &Waker::noop()).is_ready();
        let events = h.writer.events.borrow().clone();
        let _ = renderer.unmount();
        Outcome {
            case: Case::SuspendedCommit,
            pending_before_trigger,
            pending_before_ack,
            exit_before_flushes: true,
            all_settled,
            post_exit_immediate,
            exit_kind: "commit".into(),
            events,
        }
    }

    fn run_teardown_case(case: Case) -> Outcome {
        let (h, mut renderer) = Harness::mount();
        renderer.wait_until_render_flush().unwrap();
        let app = h.app_slot.take().unwrap();
        h.writer.events.borrow_mut().clear();

        let mut exit_waiter = renderer.exit_waiter();
        let mut f_before = renderer.render_flush_waiter();
        let mut f_app_before = app.wait_until_render_flush();
        renderer
            .rerender(Root::with_props(SuspendedScene, h.props(true)))
            .unwrap();
        let pending_before_trigger = poll_with(&mut f_before, &named_waker("F_BEFORE", &h.wakes))
            .is_pending()
            && poll_with(&mut f_app_before, &named_waker("F_APP", &h.wakes)).is_pending()
            && poll_with(&mut exit_waiter, &named_waker("EXIT", &h.wakes)).is_pending();

        match case {
            Case::SuspendedUnmount => {
                h.writer.hold.set(true);
                renderer.begin_unmount().unwrap();
            }
            Case::ErrorExit => {
                h.writer.hold.set(true);
                app.exit_error(io::Error::other("boom"));
                let _ = renderer.wait_until_render_flush();
            }
            Case::BrokenWriter => {
                h.writer.fail.set(true);
                renderer.begin_unmount().unwrap();
            }
            Case::SuspendedCommit | Case::UnmountBeforeMount => unreachable!(),
        }

        let mut f_cleanup = h.cleanup_flush.borrow_mut().take().unwrap();
        let mut f_during = renderer.render_flush_waiter();
        let pending_before_ack = matches!(case, Case::BrokenWriter)
            || (renderer.wait_until_render_flush().unwrap_err().kind()
                == io::ErrorKind::WouldBlock
                && poll_with(&mut f_cleanup, &named_waker("F_CLEANUP", &h.wakes)).is_pending()
                && poll_with(&mut f_during, &named_waker("F_DURING", &h.wakes)).is_pending()
                && !f_before.is_settled()
                && !f_app_before.is_settled()
                && !exit_waiter.is_settled());

        if !matches!(case, Case::BrokenWriter) {
            h.writer.record("BEFORE_ACK");
            h.writer.hold.set(false);
            // Flush must resolve cleanly even on ErrorExit.
            renderer.wait_until_render_flush().unwrap();
        }

        let exit_kind = classify_exit(poll_with(&mut exit_waiter, &Waker::noop()));
        let all_settled = [
            &mut f_before,
            &mut f_app_before,
            &mut f_cleanup,
            &mut f_during,
        ]
        .into_iter()
        .all(|flush| poll_with(flush, &Waker::noop()).is_ready());
        let mut f_after = renderer.render_flush_waiter();
        let mut f_app_after = app.wait_until_render_flush();
        let post_exit_immediate = renderer.wait_until_render_flush().is_ok()
            && poll_with(&mut f_after, &Waker::noop()).is_ready()
            && poll_with(&mut f_app_after, &Waker::noop()).is_ready();

        let order = h.wakes.lock().unwrap().clone();
        let required: &[&str] = if matches!(case, Case::BrokenWriter) {
            &["F_BEFORE", "F_APP"]
        } else {
            &["F_BEFORE", "F_APP", "F_CLEANUP", "F_DURING"]
        };
        let exit_before_flushes =
            order.first() == Some(&"EXIT") && required.iter().all(|tag| order.contains(tag));
        let events = h.writer.events.borrow().clone();
        let _ = renderer.unmount();

        Outcome {
            case,
            pending_before_trigger,
            pending_before_ack,
            exit_before_flushes,
            all_settled,
            post_exit_immediate,
            exit_kind,
            events,
        }
    }

    // [spec:dtui:req:ink.runtime.pending/test]
    #[test]
    fn concurrent_flushes_settle_on_commit_or_exit() -> Result<(), String> {
        fn run(case: Case) -> Outcome {
            match case {
                Case::UnmountBeforeMount => run_unmount_before_mount(),
                Case::SuspendedCommit => run_suspended_commit(),
                Case::SuspendedUnmount | Case::ErrorExit | Case::BrokenWriter => {
                    run_teardown_case(case)
                }
            }
        }

        fn check(
            Outcome {
                case,
                pending_before_trigger,
                pending_before_ack,
                exit_before_flushes,
                all_settled,
                post_exit_immediate,
                exit_kind,
                events,
            }: Outcome,
        ) -> Result<(), String> {
            if !pending_before_trigger
                || !pending_before_ack
                || !exit_before_flushes
                || !all_settled
                || !post_exit_immediate
            {
                return Err(format!("failed flags for {events:?}"));
            }
            let (expected_exit, expected_events): (&str, &[&str]) = match case {
                Case::SuspendedCommit => (
                    "commit",
                    &[
                        "BEFORE_COMMIT",
                        "W:loading",
                        "C",
                        "BEFORE_ACK",
                        "A",
                        "W:ready",
                        "C",
                    ],
                ),
                Case::SuspendedUnmount => ("empty", &["CLEANUP", "W_SHOW", "BEFORE_ACK", "A"]),
                Case::UnmountBeforeMount => ("empty", &["W_SHOW", "BEFORE_ACK", "A"]),
                Case::ErrorExit => ("err:boom", &["CLEANUP", "W_SHOW", "BEFORE_ACK", "A"]),
                Case::BrokenWriter => ("empty", &["CLEANUP"]),
            };
            if exit_kind != expected_exit || events != expected_events {
                return Err(format!(
                    "expected ({expected_exit}, {expected_events:?}), got ({exit_kind}, {events:?})"
                ));
            }
            Ok(())
        }

        for case in [
            Case::SuspendedCommit,
            Case::SuspendedUnmount,
            Case::UnmountBeforeMount,
            Case::ErrorExit,
            Case::BrokenWriter,
        ] {
            check(run(case))?;
        }
        Ok(())
    }

    #[test]
    fn dropped_flush_waiters_do_not_stall_idle_detection() {
        let mut renderer = Renderer::mount(
            VirtualDom::new(|| rsx! { text { "idle" } }),
            io::sink(),
            Options {
                concurrent: true,
                ..Options::default()
            },
        )
        .unwrap();
        let waiter = renderer.render_flush_waiter();
        assert!(!waiter.is_settled());
        drop(waiter);
        renderer.wait_until_render_flush().unwrap();
        assert!(renderer.is_idle());
        renderer.unmount().unwrap();
    }
}
