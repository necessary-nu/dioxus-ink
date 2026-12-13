use super::{App, Renderer, writers};
use dioxus_core::prelude::*;
use std::{
    any::Any,
    cell::RefCell,
    fmt,
    future::Future,
    io::{self, Write},
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

#[derive(Clone)]
// [spec:dtui:req:ink.runtime.exit]
pub struct ExitValue {
    type_name: &'static str,
    value: Rc<dyn Any>,
}

impl ExitValue {
    pub fn new<T: 'static>(value: T) -> Self {
        Self {
            type_name: std::any::type_name::<T>(),
            value: Rc::new(value),
        }
    }

    pub fn type_name(&self) -> &'static str {
        self.type_name
    }

    pub fn downcast_ref<T: 'static>(&self) -> Option<&T> {
        self.value.downcast_ref::<T>()
    }

    pub fn try_into_inner<T: 'static>(self) -> Result<T, Self> {
        let type_name = self.type_name;
        match Rc::downcast::<T>(self.value) {
            Ok(rc) => Rc::try_unwrap(rc).map_err(|rc| Self {
                type_name,
                value: rc,
            }),
            Err(value) => Err(Self { type_name, value }),
        }
    }
}

impl fmt::Debug for ExitValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ExitValue").field(&self.type_name).finish()
    }
}

#[derive(Debug)]
// [spec:dtui:req:ink.runtime.exit]
pub enum ExitResult {
    Empty,
    Value(ExitValue),
    Error(io::Error),
}

impl ExitResult {
    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }

    pub fn value_ref<T: 'static>(&self) -> Option<&T> {
        match self {
            Self::Value(value) => value.downcast_ref::<T>(),
            _ => None,
        }
    }

    pub fn into_result(self) -> io::Result<Option<ExitValue>> {
        match self {
            Self::Empty => Ok(None),
            Self::Value(value) => Ok(Some(value)),
            Self::Error(error) => Err(error),
        }
    }

    pub fn into_code(self) -> io::Result<i32> {
        match self {
            Self::Empty => Ok(0),
            Self::Value(value) => Ok(value.downcast_ref::<i32>().copied().unwrap_or(0)),
            Self::Error(error) => Err(error),
        }
    }

    fn clone_outcome(&self) -> Self {
        match self {
            Self::Empty => Self::Empty,
            Self::Value(value) => Self::Value(value.clone()),
            Self::Error(error) => Self::Error(io::Error::new(error.kind(), error.to_string())),
        }
    }
}

impl From<io::Result<i32>> for ExitResult {
    fn from(result: io::Result<i32>) -> Self {
        match result {
            Ok(code) => Self::Value(ExitValue::new(code)),
            Err(error) => Self::Error(error),
        }
    }
}

impl From<io::Error> for ExitResult {
    fn from(error: io::Error) -> Self {
        Self::Error(error)
    }
}

#[derive(Default)]
struct State {
    settled: Option<ExitResult>,
    settlements: usize,
    waiters: Vec<Rc<RefCell<Option<Waker>>>>,
}

impl State {
    fn settle(&mut self, outcome: ExitResult) -> Vec<Waker> {
        if self.settled.is_some() {
            return Vec::new();
        }
        self.settled = Some(outcome);
        self.settlements += 1;
        std::mem::take(&mut self.waiters)
            .into_iter()
            .filter_map(|slot| slot.borrow_mut().take())
            .collect()
    }
}

enum Lifecycle {
    Active,
    Flushing(Option<ExitResult>),
    Settled,
}

pub(super) struct Host {
    lifecycle: Lifecycle,
    state: Rc<RefCell<State>>,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            lifecycle: Lifecycle::Active,
            state: Rc::new(RefCell::new(State::default())),
        }
    }
}

impl Host {
    pub(super) fn is_started(&self) -> bool {
        !matches!(self.lifecycle, Lifecycle::Active)
    }

    pub(super) fn is_settled(&self) -> bool {
        matches!(self.lifecycle, Lifecycle::Settled)
    }

    pub(super) fn begin_flushing(&mut self, outcome: ExitResult) {
        if matches!(self.lifecycle, Lifecycle::Active) {
            self.lifecycle = Lifecycle::Flushing(Some(outcome));
        }
    }

    pub(super) fn finish(&mut self) -> ExitResult {
        let outcome = match &mut self.lifecycle {
            Lifecycle::Flushing(pending) => pending.take().unwrap_or(ExitResult::Empty),
            Lifecycle::Active => ExitResult::Empty,
            Lifecycle::Settled => {
                return self
                    .state
                    .borrow()
                    .settled
                    .as_ref()
                    .map(ExitResult::clone_outcome)
                    .unwrap_or(ExitResult::Empty);
            }
        };
        self.lifecycle = Lifecycle::Settled;
        let result = outcome.clone_outcome();
        let wakers = self.state.borrow_mut().settle(outcome);
        for waker in wakers {
            waker.wake();
        }
        result
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if !self.is_settled() {
            let _ = self.finish();
        }
    }
}

/// Future that settles once after the session's last writable shutdown operation completes.
// [spec:dtui:req:ink.runtime.exit]
pub struct ExitWaiter {
    state: Rc<RefCell<State>>,
    waker: Rc<RefCell<Option<Waker>>>,
    registered: bool,
    completed: bool,
}

impl ExitWaiter {
    pub fn is_settled(&self) -> bool {
        self.state.borrow().settled.is_some()
    }
}

impl Future for ExitWaiter {
    type Output = ExitResult;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<ExitResult> {
        if self.completed {
            panic!("ExitWaiter polled after completion");
        }
        let mut state = self.state.borrow_mut();
        if let Some(outcome) = state.settled.as_ref().map(ExitResult::clone_outcome) {
            drop(state);
            self.completed = true;
            return Poll::Ready(outcome);
        }
        *self.waker.borrow_mut() = Some(cx.waker().clone());
        let needs_register = !self.registered;
        if needs_register {
            state.waiters.push(self.waker.clone());
        }
        drop(state);
        if needs_register {
            self.registered = true;
        }
        Poll::Pending
    }
}

impl Drop for ExitWaiter {
    fn drop(&mut self) {
        if self.registered {
            self.state
                .borrow_mut()
                .waiters
                .retain(|slot| !Rc::ptr_eq(slot, &self.waker));
        }
    }
}

impl App {
    // [spec:dtui:req:ink.runtime.exit]
    pub fn exit_empty(self) {
        self.request_exit(ExitResult::Empty);
    }

    // [spec:dtui:req:ink.runtime.exit]
    pub fn exit_value<T: 'static>(self, value: T) {
        self.request_exit(ExitResult::Value(ExitValue::new(value)));
    }

    // [spec:dtui:req:ink.runtime.exit]
    pub fn exit_error(self, error: io::Error) {
        self.request_exit(ExitResult::Error(error));
    }

    pub(super) fn request_exit(mut self, outcome: ExitResult) {
        if self.headless {
            return;
        }
        if let Ok(mut requests) = self.requests.try_write()
            && !requests.exit_locked
        {
            requests.exit.get_or_insert(outcome);
        }
    }
}

impl<W: Write> Renderer<W> {
    /// True when no active input, raw-mode/stdin subscription, animation timer,
    /// concurrent work, pending frame, pending flush, or dirty DOM work remains.
    // [spec:dtui:req:ink.runtime.exit]
    pub fn is_idle(&mut self) -> bool {
        if self.exit.is_started() {
            return false;
        }
        !self.has_external_work() && !self.has_runnable_work()
    }

    fn has_external_work(&self) -> bool {
        crate::input::input_active(&self.dom)
            || self.stdin.is_active()
            || self.input_decoder.next_flush().is_some()
            || self.next_animation_tick().is_some()
            || self.app.concurrent.peek().has_active_transitions()
    }

    fn has_runnable_work(&mut self) -> bool {
        let pending_logs = self
            .app
            .requests
            .try_peek()
            .is_ok_and(|requests| !requests.logs.borrow().is_empty());
        self.has_pending_concurrent_work()
            || self.frames.pending
            || self.has_pending_flush()
            || pending_logs
            || self.has_dirty_dom()
    }

    // [spec:dtui:req:ink.runtime.exit]
    pub fn exit_waiter(&self) -> ExitWaiter {
        ExitWaiter {
            state: self.exit.state.clone(),
            waker: Rc::new(RefCell::new(None)),
            registered: false,
            completed: false,
        }
    }

    /// Starts tearing down the session without consuming the renderer so a slow writer
    /// can retry flushing before [`Self::wait_until_exit`] settles.
    // [spec:dtui:req:ink.runtime.exit]
    pub fn begin_unmount(&mut self) -> io::Result<()> {
        if self.exit.is_started() {
            return self.try_finish_shutdown();
        }
        self.start_teardown()?;
        self.try_finish_shutdown()
    }

    /// Returns `io::ErrorKind::WouldBlock` while active work remains or the writer delays flushing.
    // [spec:dtui:req:ink.runtime.exit]
    pub fn wait_until_exit(&mut self) -> io::Result<ExitResult> {
        if self.exit.is_settled() {
            return Ok(self.exit.finish());
        }
        if !self.exit.is_started() {
            if !self.exited() {
                if self.has_external_work() {
                    return Err(io::ErrorKind::WouldBlock.into());
                }
                if self.has_pending_concurrent_work() {
                    self.flush_concurrent()?;
                }
                if !self.exited() && self.has_runnable_work() {
                    self.wait_until_render_flush()?;
                }
                if !self.exited() && !self.is_idle() {
                    return Err(io::ErrorKind::WouldBlock.into());
                }
            }
            self.start_teardown()?;
        }
        self.complete_shutdown(false)
    }

    pub(super) fn start_teardown(&mut self) -> io::Result<()> {
        let logs = self.app.requests.peek().logs.clone();
        let mounted = self.app.concurrent.peek().is_mounted();
        self.output.begin_unmount();
        if mounted
            && (self.output.options.debug
                || self.frames.pending
                || !logs.borrow().is_empty()
                || self.output.needs_unmount_render())
        {
            self.render()?;
        }
        let outcome = {
            let mut requests = self.app.requests.write();
            requests.exit_locked = true;
            requests.exit.take().unwrap_or(ExitResult::Empty)
        };
        if matches!(self.exit.lifecycle, Lifecycle::Active) {
            self.exit.lifecycle = Lifecycle::Flushing(Some(outcome));
        }
        // Keep the alternate buffer active while component destructors use the streams.
        drop(std::mem::replace(
            &mut self.dom,
            VirtualDom::new(|| VNode::empty()),
        ));
        writers::Delivery::Cleanup.send(&mut self.output, &mut self.stderr, logs.take())?;
        self.stdin.close()?;
        self.registration.take();
        self.output.prepare_shutdown();
        Ok(())
    }

    pub(super) fn try_finish_shutdown(&mut self) -> io::Result<()> {
        if !matches!(self.exit.lifecycle, Lifecycle::Flushing(_)) {
            return Ok(());
        }
        match self.complete_shutdown(true) {
            Ok(_) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(()),
            Err(error) => Err(error),
        }
    }

    pub(super) fn complete_shutdown(&mut self, propagate_fatal: bool) -> io::Result<ExitResult> {
        if !matches!(self.exit.lifecycle, Lifecycle::Flushing(_)) {
            return Ok(self.exit.finish());
        }
        match self.output.flush_shutdown() {
            Ok(()) => {
                self.flush.close();
                Ok(self.exit.finish())
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Err(error),
            Err(error) => {
                // Non-writable output streams cannot accept further shutdown bytes; settle once
                // so waiters never hang.
                self.flush.close();
                let outcome = self.exit.finish();
                if propagate_fatal {
                    Err(error)
                } else {
                    Ok(outcome)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        task::Wake,
        time::Duration,
    };

    #[derive(Clone, Default)]
    struct SlowWriter {
        events: Rc<RefCell<Vec<String>>>,
        bytes: Rc<RefCell<Vec<u8>>>,
        hold: Rc<Cell<bool>>,
        pending: Rc<Cell<bool>>,
        fail: Rc<Cell<bool>>,
        max_write: Rc<Cell<Option<usize>>>,
    }

    impl Write for SlowWriter {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            if self.fail.get() {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed"));
            }
            let count = self
                .max_write
                .get()
                .map_or(data.len(), |limit| data.len().min(limit));
            let slice = &data[..count];
            self.bytes.borrow_mut().extend_from_slice(slice);
            if !slice.is_empty() {
                if slice.windows(6).any(|window| window == b"\x1b[?25h") {
                    self.events.borrow_mut().push("W_SHOW".into());
                } else if let Some(text) = std::str::from_utf8(slice)
                    .ok()
                    .map(str::trim)
                    .filter(|text| !text.is_empty() && !text.starts_with('\x1b'))
                {
                    self.events.borrow_mut().push(format!("W:{text}"));
                }
                if self.hold.get() {
                    self.pending.set(true);
                }
            }
            Ok(count)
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
                self.events.borrow_mut().push("A".into());
            }
            Ok(())
        }
    }

    struct CountWaker(Arc<AtomicUsize>);

    impl Wake for CountWaker {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }

        fn wake_by_ref(self: &Arc<Self>) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    // [spec:dtui:req:ink.runtime.exit/test]
    #[test]
    fn exit_distinguishes_results_with_slow_writer() -> Result<(), String> {
        #[derive(Clone, Copy)]
        enum Case {
            Empty,
            Zero,
            BoolFalse,
            Text,
            Failure,
            Manual,
            CtrlC,
            IdleInteractive,
            IdlePipe,
        }

        struct Trace {
            case: Case,
            interactive: bool,
            was_idle: bool,
            pending_kind: io::ErrorKind,
            settled_before_ack: bool,
            wakes_before_ack: usize,
            settlements_before_ack: usize,
            settled_once: usize,
            settlements_after_repeat: usize,
            wakes_after_ack: usize,
            outcomes: [String; 4],
            events: Vec<String>,
        }

        fn classify(result: &ExitResult) -> String {
            match result {
                ExitResult::Empty => "empty".into(),
                ExitResult::Value(value) => {
                    if let Some(number) = value.downcast_ref::<i32>() {
                        format!("int:{number}")
                    } else if let Some(flag) = value.downcast_ref::<bool>() {
                        format!("bool:{flag}")
                    } else if let Some(text) = value.downcast_ref::<String>() {
                        format!("str:{text}")
                    } else {
                        format!("other:{}", value.type_name())
                    }
                }
                ExitResult::Error(error) => format!("err:{error}:{:?}", error.kind()),
            }
        }

        fn run(case: Case) -> Trace {
            #[derive(Clone, PartialEq)]
            struct Props {
                interactive: bool,
                active_input: bool,
                case_code: u8,
            }

            #[component]
            fn Scene(props: Props) -> Element {
                let app = use_app();
                let code = props.case_code;
                use_input(props.active_input, move |_| {
                    match code {
                        1 => app.exit_empty(),
                        2 => app.exit_value(0i32),
                        3 => app.exit_value(false),
                        4 => app.exit_value("saved".to_owned()),
                        5 => app.exit_error(io::Error::new(io::ErrorKind::WouldBlock, "app-fail")),
                        _ => {}
                    }
                    app.exit_value("ignored".to_owned());
                });
                use_drop(move || {
                    app.exit_value("drop-ignored".to_owned());
                });
                let label = if props.interactive { "tty" } else { "pipe" };
                rsx! { text { "{label}" } }
            }

            let interactive = !matches!(case, Case::IdlePipe);
            let active_input = !matches!(case, Case::IdleInteractive | Case::IdlePipe);
            let case_code = match case {
                Case::Empty => 1,
                Case::Zero => 2,
                Case::BoolFalse => 3,
                Case::Text => 4,
                Case::Failure => 5,
                Case::Manual | Case::CtrlC | Case::IdleInteractive | Case::IdlePipe => 0,
            };
            let writer = SlowWriter::default();
            let options = Options {
                interactive,
                stdout_is_tty: interactive,
                screen_reader: false,
                ..Options::default()
            };
            let dom = VirtualDom::new_with_props(
                Scene,
                Props {
                    interactive,
                    active_input,
                    case_code,
                },
            );
            let mut renderer = Renderer::mount(dom, writer.clone(), options).unwrap();
            writer.events.borrow_mut().clear();

            let wakes = Arc::new(AtomicUsize::new(0));
            let waker = Waker::from(Arc::new(CountWaker(wakes.clone())));
            let mut cx = Context::from_waker(&waker);
            let mut waiter = renderer.exit_waiter();
            let mut second_waiter = renderer.exit_waiter();

            writer.hold.set(true);
            let was_idle = match case {
                Case::Empty | Case::Zero | Case::BoolFalse | Case::Text | Case::Failure => {
                    renderer
                        .input(Input::Key(Key::press(KeyCode::Char('x'))))
                        .unwrap();
                    false
                }
                Case::CtrlC => {
                    let mut key = Key::press(KeyCode::Char('c'));
                    key.ctrl = true;
                    renderer.input(Input::Key(key)).unwrap();
                    false
                }
                Case::Manual => {
                    renderer.begin_unmount().unwrap();
                    false
                }
                Case::IdleInteractive | Case::IdlePipe => renderer.is_idle(),
            };

            let pending_kind = renderer.wait_until_exit().unwrap_err().kind();
            let settled_before_ack = waiter.is_settled()
                || Pin::new(&mut waiter).poll(&mut cx).is_ready()
                || Pin::new(&mut second_waiter).poll(&mut cx).is_ready();
            let wakes_before_ack = wakes.load(Ordering::Relaxed);
            let settlements_before_ack = renderer.exit.state.borrow().settlements;

            writer.events.borrow_mut().push("BEFORE_ACK".into());
            writer.hold.set(false);
            let outcome = renderer.wait_until_exit().unwrap();
            let settled_once = renderer.exit.state.borrow().settlements;
            let repeat = renderer.wait_until_exit().unwrap();
            renderer.begin_unmount().unwrap();
            let settlements_after_repeat = renderer.exit.state.borrow().settlements;
            let wakes_after_ack = wakes.load(Ordering::Relaxed);

            let w1 = match Pin::new(&mut waiter).poll(&mut cx) {
                Poll::Ready(result) => classify(&result),
                Poll::Pending => "pending".into(),
            };
            let w2 = match Pin::new(&mut second_waiter).poll(&mut cx) {
                Poll::Ready(result) => classify(&result),
                Poll::Pending => "pending".into(),
            };
            let events = writer.events.borrow().clone();
            let _ = renderer.unmount();
            Trace {
                case,
                interactive,
                was_idle,
                pending_kind,
                settled_before_ack,
                wakes_before_ack,
                settlements_before_ack,
                settled_once,
                settlements_after_repeat,
                wakes_after_ack,
                outcomes: [classify(&outcome), classify(&repeat), w1, w2],
                events,
            }
        }

        fn check(
            Trace {
                case,
                interactive,
                was_idle,
                pending_kind,
                settled_before_ack,
                wakes_before_ack,
                settlements_before_ack,
                settled_once,
                settlements_after_repeat,
                wakes_after_ack,
                outcomes,
                events,
            }: Trace,
        ) -> Result<(), String> {
            let expect_idle = matches!(case, Case::IdleInteractive | Case::IdlePipe);
            if was_idle != expect_idle {
                return Err(format!("expected idle={expect_idle}, got {was_idle}"));
            }
            if pending_kind != io::ErrorKind::WouldBlock {
                return Err(format!(
                    "expected WouldBlock while writer held, got {pending_kind:?}"
                ));
            }
            if settled_before_ack || wakes_before_ack != 0 || settlements_before_ack != 0 {
                return Err("waiter settled before shutdown acknowledgement".into());
            }
            if settled_once != 1 || settlements_after_repeat != 1 || wakes_after_ack != 2 {
                return Err(format!(
                    "expected single settlement ({settled_once}/{settlements_after_repeat}) and 2 wakes ({wakes_after_ack})"
                ));
            }
            let expected = match case {
                Case::Empty
                | Case::Manual
                | Case::CtrlC
                | Case::IdleInteractive
                | Case::IdlePipe => "empty",
                Case::Zero => "int:0",
                Case::BoolFalse => "bool:false",
                Case::Text => "str:saved",
                Case::Failure => "err:app-fail:WouldBlock",
            };
            for got in &outcomes {
                if got != expected {
                    return Err(format!("expected {expected}, got {got}"));
                }
            }
            let expected_events: &[&str] = if interactive {
                &["W_SHOW", "BEFORE_ACK", "A"]
            } else {
                &["W:pipe", "BEFORE_ACK", "A"]
            };
            if events != expected_events {
                return Err(format!(
                    "expected events {expected_events:?}, got {events:?}"
                ));
            }
            Ok(())
        }

        for case in [
            Case::Empty,
            Case::Zero,
            Case::BoolFalse,
            Case::Text,
            Case::Failure,
            Case::Manual,
            Case::CtrlC,
            Case::IdleInteractive,
            Case::IdlePipe,
        ] {
            check(run(case))?;
        }
        Ok(())
    }

    #[test]
    fn active_work_blocks_idle_exit_until_released() {
        fn app() -> Element {
            let mut active = use_signal(|| true);
            use_input(active(), move |_| active.set(false));
            let _ = use_animation(Duration::from_millis(50), active());
            rsx! { text { "{active}" } }
        }

        let writer = SlowWriter::default();
        let options = Options {
            interactive: true,
            stdout_is_tty: true,
            screen_reader: false,
            ..Options::default()
        };
        let mut renderer = Renderer::mount(VirtualDom::new(app), writer.clone(), options).unwrap();
        let mut waiter = renderer.exit_waiter();
        assert!(!renderer.is_idle());
        assert_eq!(
            renderer.wait_until_exit().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert!(!waiter.is_settled());

        writer.hold.set(true);
        renderer
            .input(Input::Key(Key::press(KeyCode::Char('d'))))
            .unwrap();
        writer.hold.set(false);
        renderer.wait_until_render_flush().unwrap();
        assert!(renderer.is_idle());

        writer.hold.set(true);
        assert_eq!(
            renderer.wait_until_exit().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert!(!waiter.is_settled());
        writer.hold.set(false);
        let outcome = renderer.wait_until_exit().unwrap();
        assert!(outcome.is_empty());
        assert!(matches!(
            Pin::new(&mut waiter).poll(&mut Context::from_waker(Waker::noop())),
            Poll::Ready(ExitResult::Empty)
        ));
    }

    #[test]
    fn partial_shutdown_writes_and_closed_streams_settle_once() {
        let writer = SlowWriter::default();
        writer.max_write.set(Some(2));
        writer.hold.set(true);
        let mut renderer = Renderer::mount(
            VirtualDom::new(|| rsx! { text { "hello" } }),
            writer.clone(),
            Options::default(),
        )
        .unwrap();
        assert_eq!(
            renderer.wait_until_exit().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        writer.hold.set(false);
        assert!(renderer.wait_until_exit().unwrap().is_empty());
        assert_eq!(String::from_utf8_lossy(&writer.bytes.borrow()), "hello\n");

        let writer = SlowWriter::default();
        let mut renderer = Renderer::mount(
            VirtualDom::new(|| {
                let app = use_app();
                use_input(true, move |_| app.exit_value("kept".to_owned()));
                rsx! { text { "live" } }
            }),
            writer.clone(),
            Options {
                interactive: true,
                stdout_is_tty: true,
                screen_reader: false,
                ..Options::default()
            },
        )
        .unwrap();
        let waiter = renderer.exit_waiter();
        renderer
            .input(Input::Key(Key::press(KeyCode::Enter)))
            .unwrap();
        writer.fail.set(true);
        let outcome = renderer.wait_until_exit().unwrap();
        assert_eq!(
            outcome.value_ref::<String>().map(String::as_str),
            Some("kept")
        );
        assert!(waiter.is_settled());
        assert_eq!(renderer.exit.state.borrow().settlements, 1);
    }
}
