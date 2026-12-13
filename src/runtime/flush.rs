mod pending;

use super::{App, Renderer, Update};
use dioxus_core::prelude::ReadableExt;
use std::{
    cell::RefCell,
    future::Future,
    io::{self, Write},
    pin::Pin,
    rc::{Rc, Weak},
    task::{Context, Poll, Waker},
};

#[derive(Default)]
struct Waiter {
    ready: bool,
    waker: Option<Waker>,
}

struct State {
    closed: bool,
    unmounting: bool,
    waiters: Vec<Weak<RefCell<Waiter>>>,
}

#[derive(Clone)]
pub(super) struct Queue(Rc<RefCell<State>>);

impl Default for Queue {
    fn default() -> Self {
        Self::detached()
    }
}

impl Queue {
    fn detached() -> Self {
        Self(Rc::new(RefCell::new(State {
            closed: true,
            unmounting: false,
            waiters: Vec::new(),
        })))
    }

    fn live() -> Self {
        Self(Rc::new(RefCell::new(State {
            closed: false,
            unmounting: false,
            waiters: Vec::new(),
        })))
    }

    fn register(&self) -> RenderFlush {
        let mut state = self.0.borrow_mut();
        if state.closed {
            return RenderFlush { waiter: None };
        }
        state.waiters.retain(|waiter| waiter.strong_count() > 0);
        let waiter = Rc::new(RefCell::new(Waiter::default()));
        state.waiters.push(Rc::downgrade(&waiter));
        RenderFlush {
            waiter: Some(waiter),
        }
    }

    fn has_waiters(&self) -> bool {
        let mut state = self.0.borrow_mut();
        state.waiters.retain(|waiter| waiter.strong_count() > 0);
        !state.waiters.is_empty()
    }

    fn take_waiters(&self) -> Vec<Rc<RefCell<Waiter>>> {
        std::mem::take(&mut self.0.borrow_mut().waiters)
            .into_iter()
            .filter_map(|waiter| waiter.upgrade())
            .collect()
    }

    fn begin_unmount(&self) {
        self.0.borrow_mut().unmounting = true;
    }

    fn is_unmounting(&self) -> bool {
        self.0.borrow().unmounting
    }

    fn close(&self) {
        let waiters = {
            let mut state = self.0.borrow_mut();
            state.closed = true;
            std::mem::take(&mut state.waiters)
        };
        release(
            waiters
                .into_iter()
                .filter_map(|waiter| waiter.upgrade())
                .collect(),
        );
    }
}

pub(super) struct Host(Queue);

impl Host {
    pub(super) fn new() -> Self {
        Self(Queue::live())
    }

    pub(super) fn queue(&self) -> Queue {
        self.0.clone()
    }

    pub(super) fn register(&self) -> RenderFlush {
        self.0.register()
    }

    pub(super) fn has_waiters(&self) -> bool {
        self.0.has_waiters()
    }

    pub(super) fn begin_unmount(&self) {
        self.0.begin_unmount();
    }

    pub(super) fn is_unmounting(&self) -> bool {
        self.0.is_unmounting()
    }

    fn take_waiters(&self) -> Vec<Rc<RefCell<Waiter>>> {
        self.0.take_waiters()
    }

    pub(super) fn close(&self) {
        self.0.close();
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.0.close();
    }
}

fn release(waiters: Vec<Rc<RefCell<Waiter>>>) {
    for waiter in waiters {
        let waker = {
            let mut state = waiter.borrow_mut();
            state.ready = true;
            state.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// Future resolved after pending effects, throttled output and writer acknowledgement complete.
// [spec:dtui:req:ink.runtime.flush]
pub struct RenderFlush {
    waiter: Option<Rc<RefCell<Waiter>>>,
}

impl RenderFlush {
    pub fn is_settled(&self) -> bool {
        self.waiter
            .as_ref()
            .is_none_or(|waiter| waiter.borrow().ready)
    }
}

impl Future for RenderFlush {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let Some(waiter) = &self.waiter else {
            return Poll::Ready(());
        };
        let mut state = waiter.borrow_mut();
        if state.ready {
            drop(state);
            self.waiter = None;
            Poll::Ready(())
        } else {
            state.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

impl App {
    /// Register a flush barrier immediately. Resolves without waiting when detached or unmounted.
    // [spec:dtui:req:ink.runtime.flush]
    pub fn wait_until_render_flush(self) -> RenderFlush {
        self.requests
            .try_peek()
            .map(|requests| requests.flush.register())
            .unwrap_or(RenderFlush { waiter: None })
    }
}

impl<W: Write> Renderer<W> {
    /// Drain pending effects, concurrent work, throttled output and writer acknowledgement.
    /// Returns `io::ErrorKind::WouldBlock` while the writer delays acknowledgement.
    // [spec:dtui:req:ink.runtime.flush]
    pub fn wait_until_render_flush(&mut self) -> io::Result<()> {
        self.wait_until_concurrent_render_flush()
    }

    pub(super) fn has_pending_flush(&self) -> bool {
        self.flush.has_waiters()
            || self.output.flush_pending
            || self.suspend.has_pending_completions()
    }

    pub(super) fn release_flush_waiters(&mut self) {
        let waiters = self.flush.take_waiters();
        if !waiters.is_empty() {
            release(waiters);
            self.dom.process_events();
        }
    }

    pub(super) fn has_dirty_dom(&mut self) -> bool {
        std::pin::pin!(self.dom.wait_for_work())
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_ready()
    }

    pub(super) fn settle_flush(
        &mut self,
        mut request: Update,
        mut debug_commit: bool,
        mut run_dom: bool,
        propagate_would_block: bool,
    ) -> io::Result<()> {
        for _ in 0..64 {
            if run_dom {
                self.dom.render_immediate(&mut self.tree);
                crate::input::finish_commit(&self.dom);
            }
            if self.handle_root_error()? {
                return match self.complete_shutdown() {
                    Ok(_) => Ok(()),
                    Err(error)
                        if !propagate_would_block && error.kind() == io::ErrorKind::WouldBlock =>
                    {
                        Ok(())
                    }
                    Err(error) => Err(error),
                };
            }
            if self.exited() {
                if propagate_would_block {
                    self.start_teardown();
                    return self.complete_shutdown().map(|_| ());
                }
                return Ok(());
            }
            run_dom = true;
            if self.is_suspended() || self.suspend.has_active_callback() {
                if self.is_suspended() {
                    self.app.requests.peek().logs.borrow_mut().clear();
                }
                if self.suspend.is_callback_done() {
                    self.finish_async_suspend()?;
                    request = Update::Scheduled;
                    debug_commit = false;
                } else if self.suspend.has_pending_resume() {
                    self.finish_manual_resume()?;
                    request = Update::Scheduled;
                    debug_commit = false;
                } else if self.is_suspended() {
                    self.release_flush_waiters();
                    return Ok(());
                }
            }
            if !self.is_suspended() && self.suspend.has_pending_requests() {
                if !self.app.requests.peek().logs.borrow().is_empty() || self.frames.pending {
                    self.deliver_and_draw(Update::Flush, debug_commit, true)?;
                }
                self.drain_suspend_requests()?;
                if self.is_suspended() {
                    self.release_flush_waiters();
                    return Ok(());
                }
            }
            self.deliver_and_draw(request, debug_commit, true)?;
            request = Update::Scheduled;
            debug_commit = false;
            let dirty = self.has_dirty_dom();
            let pending_logs = !self.app.requests.peek().logs.borrow().is_empty();
            let cursor_changed = self
                .app
                .cursor
                .peek()
                .has_pending_change(self.output.cursor);
            let pending_suspend = self.suspend.has_pending_requests()
                || self.suspend.is_callback_done()
                || self.suspend.has_pending_resume();
            if !dirty
                && !pending_logs
                && !cursor_changed
                && !self.frames.pending
                && !pending_suspend
            {
                break;
            }
        }
        match self.output.flush() {
            Ok(()) => {
                let had_suspend = self.suspend.has_pending_completions();
                self.release_suspend_completions();
                if had_suspend && !self.exit.is_started() && !self.is_suspended() {
                    let dirty = self.has_dirty_dom();
                    self.dom.render_immediate(&mut self.tree);
                    crate::input::finish_commit(&self.dom);
                    if !self.app.requests.peek().logs.borrow().is_empty() || dirty {
                        let follow_up = if propagate_would_block {
                            Update::Flush
                        } else {
                            Update::Scheduled
                        };
                        self.deliver_and_draw(follow_up, false, propagate_would_block)?;
                    }
                    if self.suspend.has_pending_requests() {
                        self.drain_suspend_requests()?;
                    }
                }
                if self.flush.is_unmounting() || self.exited() {
                    return Ok(());
                }
                // Take waiters before waking so continuations requesting another flush join the next barrier.
                self.release_flush_waiters();
                Ok(())
            }
            Err(error) if !propagate_would_block && error.kind() == io::ErrorKind::WouldBlock => {
                Ok(())
            }
            Err(error) => Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{prelude::*, runtime::FrameOptions};
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
        time::Duration,
    };

    #[derive(Clone, Default)]
    struct SharedWriter {
        events: Rc<RefCell<Vec<String>>>,
        bytes: Rc<RefCell<Vec<u8>>>,
        hold: Rc<Cell<bool>>,
        pending: Rc<Cell<bool>>,
        fail: Rc<Cell<bool>>,
    }

    impl SharedWriter {
        fn record(&self, event: impl Into<String>) {
            self.events.borrow_mut().push(event.into());
        }

        fn take(&self) -> Vec<String> {
            self.events.take()
        }
    }

    impl Write for SharedWriter {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.bytes.borrow_mut().extend_from_slice(data);
            let text = strip_ansi(&String::from_utf8_lossy(data));
            let text = text.trim();
            if !text.is_empty() {
                self.record(format!("W:{text}"));
                if self.hold.get() {
                    self.pending.set(true);
                } else {
                    self.record(format!("A:{text}"));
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

    pub(super) fn strip_ansi(text: &str) -> String {
        let mut out = String::new();
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '\x1b' && chars.peek() == Some(&'[') {
                chars.next();
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
                continue;
            }
            out.push(ch);
        }
        out
    }

    #[derive(Clone, PartialEq)]
    struct FlushProps {
        events: Rc<RefCell<Vec<String>>>,
        app_waits: bool,
    }

    #[component]
    fn EffectPanel(props: FlushProps) -> Element {
        let mut step = use_signal(|| 0u32);
        let mut derived = use_signal(|| false);
        let app = use_app();
        use_input(true, move |_| step.set(1));
        let events = props.events.clone();
        let app_waits = props.app_waits;
        use_effect(move || {
            let current = step();
            let fx = derived();
            events.borrow_mut().push(format!("E:{current}:{fx}"));
            if current == 1 && !fx {
                derived.set(true);
                if app_waits {
                    let events = events.clone();
                    spawn(async move {
                        app.wait_until_render_flush().await;
                        events.borrow_mut().push("P".into());
                    });
                }
            }
        });
        let suffix = if derived() { "!" } else { "" };
        rsx! { text { "v{step}{suffix}" } }
    }

    // [spec:dtui:req:ink.runtime.flush/test]
    #[test]
    fn waiters_observe_effects_writes_and_acknowledgement() -> Result<(), String> {
        #[derive(Clone, Copy)]
        enum Mode {
            HostOnly,
            AppOnly,
            Both,
        }

        struct Trace {
            mode: Mode,
            events: Vec<String>,
        }

        fn run(mode: Mode) -> Trace {
            let writer = SharedWriter::default();
            let events = writer.events.clone();
            let callback = events.clone();
            let clock = Rc::new(Cell::new(0u64));
            let read_clock = clock.clone();
            let config = Options {
                interactive: true,
                screen_reader: false,
                max_fps: 1,
                ..Options::default()
            }
            .with_on_render(move |_| callback.borrow_mut().push("C".into()))
            .with_clock(move || Duration::from_millis(read_clock.get()));
            let dom = VirtualDom::new_with_props(
                EffectPanel,
                FlushProps {
                    events: events.clone(),
                    app_waits: !matches!(mode, Mode::HostOnly),
                },
            );
            let mut renderer = Renderer::mount(dom, writer.clone(), config).unwrap();
            renderer.wait_until_render_flush().unwrap();
            writer.take();

            writer.hold.set(true);
            clock.set(1);
            renderer
                .input(Input::Key(Key::press(KeyCode::Char('x'))))
                .unwrap();

            match mode {
                Mode::HostOnly | Mode::Both => {
                    let err = renderer.wait_until_render_flush().unwrap_err();
                    assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
                }
                Mode::AppOnly => {
                    renderer.tick(Duration::from_millis(1)).unwrap();
                }
            }
            writer.record("BEFORE_ACK");

            writer.hold.set(false);
            match mode {
                Mode::HostOnly | Mode::Both => {
                    renderer.wait_until_render_flush().unwrap();
                    writer.record("H");
                }
                Mode::AppOnly => {
                    renderer.tick(Duration::from_millis(2)).unwrap();
                }
            }
            let events = writer.take();
            renderer.unmount().unwrap();
            Trace { mode, events }
        }

        fn check(Trace { mode, events }: Trace) -> Result<(), String> {
            let expected: &[&str] = match mode {
                Mode::HostOnly => &[
                    "E:1:false",
                    "W:v1!",
                    "C",
                    "E:1:true",
                    "BEFORE_ACK",
                    "A",
                    "H",
                ],
                Mode::AppOnly => &[
                    "E:1:false",
                    "W:v1!",
                    "C",
                    "E:1:true",
                    "BEFORE_ACK",
                    "A",
                    "P",
                ],
                Mode::Both => &[
                    "E:1:false",
                    "W:v1!",
                    "C",
                    "E:1:true",
                    "BEFORE_ACK",
                    "A",
                    "P",
                    "H",
                ],
            };
            if events != expected {
                return Err(format!("expected {expected:?}, got {events:?}"));
            }
            Ok(())
        }

        for mode in [Mode::HostOnly, Mode::AppOnly, Mode::Both] {
            check(run(mode))?;
        }
        Ok(())
    }

    #[test]
    fn detached_and_unmounted_flushes_resolve_immediately() {
        let detached = Rc::new(Cell::new(None));
        let mut dom = VirtualDom::new_with_props(
            |slot: Rc<Cell<Option<App>>>| {
                slot.set(Some(use_app()));
                rsx! { text { "ok" } }
            },
            detached.clone(),
        );
        dom.rebuild_in_place();
        let mut flush = detached.take().unwrap().wait_until_render_flush();
        assert_eq!(
            Pin::new(&mut flush).poll(&mut Context::from_waker(Waker::noop())),
            Poll::Ready(())
        );

        fn capture(slot: Rc<Cell<Option<App>>>) -> Element {
            slot.set(Some(use_app()));
            rsx! { text { "ok" } }
        }
        let slot = Rc::new(Cell::new(None));
        let dom = VirtualDom::new_with_props(capture, slot.clone());
        let renderer = Renderer::mount(dom, io::sink(), Options::default()).unwrap();
        let app = slot.take().unwrap();
        let mut pending = app.wait_until_render_flush();
        assert_eq!(
            Pin::new(&mut pending).poll(&mut Context::from_waker(Waker::noop())),
            Poll::Pending
        );
        renderer.unmount().unwrap();
        assert_eq!(
            Pin::new(&mut pending).poll(&mut Context::from_waker(Waker::noop())),
            Poll::Ready(())
        );
        let mut after = app.wait_until_render_flush();
        assert_eq!(
            Pin::new(&mut after).poll(&mut Context::from_waker(Waker::noop())),
            Poll::Ready(())
        );
    }

    #[test]
    fn idle_flush_skips_redraw_and_errors_keep_waiters() {
        fn idle(slot: Rc<Cell<Option<App>>>) -> Element {
            slot.set(Some(use_app()));
            rsx! { text { "steady" } }
        }
        let writer = SharedWriter::default();
        let draws = Rc::new(Cell::new(0u32));
        let count = draws.clone();
        let config = Options {
            interactive: true,
            screen_reader: false,
            ..Options::default()
        }
        .with_on_render(move |_| count.set(count.get() + 1));
        let slot = Rc::new(Cell::new(None));
        let dom = VirtualDom::new_with_props(idle, slot.clone());
        let mut renderer = Renderer::mount(dom, writer.clone(), config).unwrap();
        assert_eq!(draws.get(), 1);
        renderer.wait_until_render_flush().unwrap();
        assert_eq!(draws.get(), 1);

        let app = slot.take().unwrap();
        let mut waiter = app.wait_until_render_flush();
        writer.fail.set(true);
        let err = renderer.wait_until_render_flush().unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);
        assert_eq!(
            Pin::new(&mut waiter).poll(&mut Context::from_waker(Waker::noop())),
            Poll::Pending
        );
        writer.fail.set(false);
        renderer.wait_until_render_flush().unwrap();
        assert_eq!(
            Pin::new(&mut waiter).poll(&mut Context::from_waker(Waker::noop())),
            Poll::Ready(())
        );
        renderer.unmount().unwrap();
    }

    #[test]
    fn pipe_flush_runs_effects_before_unmount_frame() {
        let writer = SharedWriter::default();
        let events = writer.events.clone();
        let dom = VirtualDom::new_with_props(
            EffectPanel,
            FlushProps {
                events: events.clone(),
                app_waits: true,
            },
        );
        let config = FrameOptions::from(Options {
            interactive: false,
            screen_reader: false,
            max_fps: 1,
            ..Options::default()
        })
        .with_clock(|| Duration::ZERO);
        let mut renderer = Renderer::mount(dom, writer.clone(), config).unwrap();
        renderer.wait_until_render_flush().unwrap();
        writer.take();

        renderer
            .input(Input::Key(Key::press(KeyCode::Char('x'))))
            .unwrap();
        renderer.wait_until_render_flush().unwrap();
        assert_eq!(writer.take(), vec!["E:1:false", "E:1:true", "P"]);
        assert!(writer.bytes.borrow().is_empty());
        renderer.unmount().unwrap();
        assert_eq!(String::from_utf8_lossy(&writer.bytes.borrow()), "v1!\n");
    }

    #[test]
    fn chained_flush_waits_for_next_barrier() {
        fn chained(events: Rc<RefCell<Vec<String>>>) -> Element {
            let mut started = use_signal(|| false);
            let app = use_app();
            let log = events.clone();
            use_input(true, move |_| {
                if !started() {
                    started.set(true);
                    let log = log.clone();
                    spawn(async move {
                        app.wait_until_render_flush().await;
                        log.borrow_mut().push("first".into());
                        app.wait_until_render_flush().await;
                        log.borrow_mut().push("second".into());
                    });
                }
            });
            rsx! { text { "{started}" } }
        }
        let writer = SharedWriter::default();
        let events = writer.events.clone();
        let dom = VirtualDom::new_with_props(chained, events.clone());
        let config = Options {
            interactive: true,
            screen_reader: false,
            ..Options::default()
        };
        let mut renderer = Renderer::mount(dom, writer.clone(), config).unwrap();
        writer.take();
        writer.hold.set(true);
        renderer
            .input(Input::Key(Key::press(KeyCode::Enter)))
            .unwrap();
        assert_eq!(writer.take(), vec!["W:true"]);
        writer.hold.set(false);
        renderer.wait_until_render_flush().unwrap();
        assert_eq!(writer.take(), vec!["A", "first"]);
        renderer.wait_until_render_flush().unwrap();
        assert_eq!(writer.take(), vec!["second"]);
        renderer.unmount().unwrap();
    }
}
