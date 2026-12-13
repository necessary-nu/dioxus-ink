use super::*;
use crate::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    io::Read,
    rc::Rc,
    time::Duration,
};

#[derive(Clone, Default)]
pub(super) struct Gate(Rc<RefCell<GateState>>);

#[derive(Default)]
struct GateState {
    ready: bool,
    wakers: Vec<Waker>,
}

impl Gate {
    pub(super) fn resolve(&self) {
        let wakers = {
            let mut state = self.0.borrow_mut();
            state.ready = true;
            std::mem::take(&mut state.wakers)
        };
        for waker in wakers {
            waker.wake();
        }
    }

    pub(super) async fn wait(&self) {
        std::future::poll_fn(|cx| {
            let mut state = self.0.borrow_mut();
            if state.ready {
                Poll::Ready(())
            } else {
                state.wakers.push(cx.waker().clone());
                Poll::Pending
            }
        })
        .await;
    }
}

#[derive(Clone, Default)]
pub(super) struct CaptureWriter {
    bytes: Rc<RefCell<Vec<u8>>>,
    pub(super) hold_flush: Rc<Cell<bool>>,
    pending_flush: Rc<Cell<bool>>,
}

impl CaptureWriter {
    pub(super) fn take(&self) -> String {
        String::from_utf8(std::mem::take(&mut *self.bytes.borrow_mut())).unwrap()
    }
}

impl Write for CaptureWriter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.bytes.borrow_mut().extend_from_slice(data);
        if self.hold_flush.get() && !data.is_empty() {
            self.pending_flush.set(true);
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.pending_flush.get() {
            if self.hold_flush.get() {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            self.pending_flush.set(false);
        }
        Ok(())
    }
}

#[derive(Clone, Default)]
pub(super) struct SharedQueue(Rc<RefCell<VecDeque<u8>>>);

impl SharedQueue {
    pub(super) fn push(&self, text: &str) {
        self.0.borrow_mut().extend(text.as_bytes());
    }

    pub(super) fn drain_all(&self) -> String {
        String::from_utf8(self.0.borrow_mut().drain(..).collect()).unwrap()
    }
}

impl Read for SharedQueue {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut queue = self.0.borrow_mut();
        if queue.is_empty() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let count = queue.len().min(buf.len());
        for byte in &mut buf[..count] {
            *byte = queue.pop_front().unwrap();
        }
        Ok(count)
    }
}

// [spec:dtui:req:ink.runtime.suspend/test]
#[test]
fn component_suspension_silences_io_and_restores_modes() -> Result<(), String> {
    #[derive(Clone)]
    struct Hooks {
        app: Rc<Cell<Option<App>>>,
        stdout: Rc<Cell<Option<OutputStream>>>,
        stderr: Rc<Cell<Option<OutputStream>>>,
        gate: Gate,
        events: Rc<RefCell<Vec<String>>>,
        paste_enabled: Rc<Cell<Option<Signal<bool>>>>,
        step: Rc<Cell<Option<Signal<u32>>>>,
    }

    impl PartialEq for Hooks {
        fn eq(&self, _: &Self) -> bool {
            true
        }
    }

    struct Trace {
        mounted: String,
        raw_after_mount: Vec<bool>,
        sync_out: String,
        sync_err: String,
        raw_after_sync: Vec<bool>,
        suspended_during_async: bool,
        idle_during_async: bool,
        async_enter: String,
        raw_after_enter: Vec<bool>,
        nested_error: String,
        consumed_while_suspended: bool,
        child_bytes: String,
        exited_on_ctrl_c: bool,
        mid_out: String,
        mid_err: String,
        suspended_after_gate: bool,
        ran_before_ack: bool,
        async_exit: String,
        async_err: String,
        raw_after_resume: Vec<bool>,
        after_frame: String,
        after_key: String,
        events: Vec<String>,
    }

    fn scene(hooks: Hooks) -> Element {
        let app = use_app();
        let stdout = use_stdout();
        let stderr = use_stderr();
        let mut step = use_signal(|| 0u32);
        let paste_enabled = use_signal(|| true);
        let mut keys = use_signal(String::new);
        hooks.app.set(Some(app));
        hooks.stdout.set(Some(stdout));
        hooks.stderr.set(Some(stderr));
        hooks.paste_enabled.set(Some(paste_enabled));
        hooks.step.set(Some(step));
        use_cursor(Some((2, 0)));
        use_paste(paste_enabled(), |_| {});
        let events_for_sync = hooks.events.clone();
        let events_for_async = hooks.events.clone();
        let gate = hooks.gate.clone();
        use_input(true, move |key| match key.input() {
            "s" => {
                stdout.write("pre-sync\n");
                let events = events_for_sync.clone();
                spawn(async move {
                    let inner_events = events.clone();
                    let res = app
                        .suspend_terminal(move || {
                            inner_events.borrow_mut().push("sync-body".into());
                            app.log("drop-sync-log");
                            app.log_error("drop-sync-err");
                            stdout.write("drop-sync-out\n");
                            stderr.write("drop-sync-stderr\n");
                            step.set(1);
                            7usize
                        })
                        .await
                        .unwrap();
                    events.borrow_mut().push(format!("sync-done:{res}"));
                    stdout.write("post-sync\n");
                });
            }
            "a" => {
                let events = events_for_async.clone();
                let gate = gate.clone();
                spawn(async move {
                    let inner_events = events.clone();
                    let res = app
                        .suspend_terminal_async(move || async move {
                            inner_events.borrow_mut().push("async-start".into());
                            app.log("drop-async-1");
                            stdout.write("drop-async-out-1\n");
                            stderr.write("drop-async-err-1\n");
                            step.set(2);
                            gate.wait().await;
                            inner_events.borrow_mut().push("async-end".into());
                            app.log("drop-async-2");
                            step.set(3);
                            "ok"
                        })
                        .await
                        .unwrap();
                    events.borrow_mut().push(format!("async-done:{res}"));
                    stdout.write("post-async\n");
                });
            }
            ch => keys.write().push_str(ch),
        });
        rsx! {
            column {
                permanent { text { key: "h0", "hist0" } }
                text { "step={step} keys={keys}" }
            }
        }
    }

    fn capture() -> Trace {
        let writer = CaptureWriter::default();
        let err_writer = CaptureWriter::default();
        let raw_log = Rc::new(RefCell::new(Vec::<bool>::new()));
        let raw_tracker = raw_log.clone();
        let queue = SharedQueue::default();
        let hooks = Hooks {
            app: Rc::new(Cell::new(None)),
            stdout: Rc::new(Cell::new(None)),
            stderr: Rc::new(Cell::new(None)),
            gate: Gate::default(),
            events: Rc::new(RefCell::new(Vec::new())),
            paste_enabled: Rc::new(Cell::new(None)),
            step: Rc::new(Cell::new(None)),
        };

        let opts = Options {
            columns: 30,
            rows: 10,
            interactive: true,
            stdout_is_tty: true,
            alternate_screen: true,
            screen_reader: false,
            incremental: true,
            ..Options::default()
        }
        .with_kitty_keyboard(
            KittyKeyboardOptions::enabled()
                .with_flags(KittyFlags::DISAMBIGUATE_ESCAPE_CODES | KittyFlags::REPORT_EVENT_TYPES),
        );

        let mut renderer = Renderer::mount_with_streams(
            VirtualDom::new_with_props(scene, hooks.clone()),
            writer.clone(),
            InputStream::with_raw_mode(queue.clone(), move |enabled| {
                raw_tracker.borrow_mut().push(enabled);
                Ok(())
            }),
            err_writer.clone(),
            opts,
        )
        .unwrap();
        let mounted = writer.take();
        let raw_after_mount = raw_log.borrow().clone();

        renderer
            .input(Input::Key(Key::press(KeyCode::Char('s'))))
            .unwrap();
        let sync_out = writer.take();
        let sync_err = err_writer.take();
        let raw_after_sync = raw_log.borrow().clone();

        renderer
            .input(Input::Key(Key::press(KeyCode::Char('a'))))
            .unwrap();
        let suspended_during_async = renderer.is_suspended();
        let idle_during_async = renderer.is_idle();
        let async_enter = writer.take();
        let raw_after_enter = raw_log.borrow().clone();

        let app = hooks.app.get().unwrap();
        let stdout = hooks.stdout.get().unwrap();
        let stderr = hooks.stderr.get().unwrap();
        let nested_error = renderer.suspend(|| ()).unwrap_err().to_string();
        queue.push("child-bytes");
        let consumed_while_suspended = renderer.read_input().unwrap();
        let child_bytes = queue.drain_all();
        let mut ctrl_c = Key::press(KeyCode::Char('c'));
        ctrl_c.ctrl = true;
        renderer.input(Input::Key(ctrl_c)).unwrap();
        let exited_on_ctrl_c = renderer.exited();
        app.log("drop-mid-log");
        app.log_error("drop-mid-err");
        stdout.write("drop-mid-out\n");
        stderr.write("drop-mid-stderr\n");
        hooks.paste_enabled.get().unwrap().set(false);
        renderer.tick(Duration::from_millis(50)).unwrap();
        renderer.render().unwrap();
        let mid_out = writer.take();
        let mid_err = err_writer.take();

        writer.hold_flush.set(true);
        hooks.gate.resolve();
        renderer.render().unwrap();
        let suspended_after_gate = renderer.is_suspended();
        let ran_before_ack = hooks.events.borrow().iter().any(|e| e == "async-done:ok");
        writer.hold_flush.set(false);
        renderer.wait_until_render_flush().unwrap();
        let async_exit = writer.take();
        let async_err = err_writer.take();
        let raw_after_resume = raw_log.borrow().clone();

        renderer
            .input(Input::Key(Key::press(KeyCode::Char('z'))))
            .unwrap();
        renderer.render().unwrap();
        let after_frame = renderer.frame.plain();
        let after_key = writer.take();
        let events = hooks.events.borrow().clone();
        renderer.unmount().unwrap();

        Trace {
            mounted,
            raw_after_mount,
            sync_out,
            sync_err,
            raw_after_sync,
            suspended_during_async,
            idle_during_async,
            async_enter,
            raw_after_enter,
            nested_error,
            consumed_while_suspended,
            child_bytes,
            exited_on_ctrl_c,
            mid_out,
            mid_err,
            suspended_after_gate,
            ran_before_ack,
            async_exit,
            async_err,
            raw_after_resume,
            after_frame,
            after_key,
            events,
        }
    }

    fn verify(
        Trace {
            mounted,
            raw_after_mount,
            sync_out,
            sync_err,
            raw_after_sync,
            suspended_during_async,
            idle_during_async,
            async_enter,
            raw_after_enter,
            nested_error,
            consumed_while_suspended,
            child_bytes,
            exited_on_ctrl_c,
            mid_out,
            mid_err,
            suspended_after_gate,
            ran_before_ack,
            async_exit,
            async_err,
            raw_after_resume,
            after_frame,
            after_key,
            events,
        }: Trace,
    ) -> Result<(), String> {
        if !mounted.contains("\x1b[?1049h")
            || !mounted.contains("\x1b[>3u")
            || !mounted.contains("\x1b[?2004h")
            || raw_after_mount != [true]
        {
            return Err(format!("bad mount: {mounted:?} raw={raw_after_mount:?}"));
        }
        if !sync_out.contains("pre-sync")
            || !sync_out.contains("\x1b[<u")
            || !sync_out.contains("\x1b[?2004l")
            || !sync_out.contains("\x1b[?1049l")
            || !sync_out.contains("\x1b[?25h")
            || !sync_out.contains("\x1b[?1049h")
            || !sync_out.contains("hist0")
            || !sync_out.contains("\x1b[>3u")
            || !sync_out.contains("\x1b[?2004h")
            || !sync_out.contains("step=1")
            || !sync_out.contains("post-sync")
            || sync_out.contains("drop-sync")
            || !sync_err.is_empty()
            || raw_after_sync != [true, false, true]
        {
            return Err(format!(
                "bad sync suspend: out={sync_out:?} err={sync_err:?} raw={raw_after_sync:?}"
            ));
        }
        if !suspended_during_async || idle_during_async {
            return Err("expected suspended non-idle state".into());
        }
        if !async_enter.contains("\x1b[<u")
            || !async_enter.contains("\x1b[?2004l")
            || !async_enter.contains("\x1b[?1049l")
            || !async_enter.contains("\x1b[?25h")
            || raw_after_enter != [true, false, true, false]
        {
            return Err(format!(
                "bad async enter: {async_enter:?} raw={raw_after_enter:?}"
            ));
        }
        if nested_error != NESTED_SUSPEND_ERROR {
            return Err(format!("unexpected nested error: {nested_error}"));
        }
        if consumed_while_suspended || child_bytes != "child-bytes" || exited_on_ctrl_c {
            return Err(format!(
                "input not silenced: consumed={consumed_while_suspended} child={child_bytes:?} exited={exited_on_ctrl_c}"
            ));
        }
        if !mid_out.is_empty() || !mid_err.is_empty() {
            return Err(format!(
                "leaked writes during suspension: out={mid_out:?} err={mid_err:?}"
            ));
        }
        if suspended_after_gate || ran_before_ack {
            return Err(format!(
                "bad async settle: suspended={suspended_after_gate} early={ran_before_ack}"
            ));
        }
        if !async_exit.contains("\x1b[?1049h")
            || !async_exit.contains("hist0")
            || !async_exit.contains("\x1b[>3u")
            || async_exit.contains("\x1b[?2004h")
            || !async_exit.contains("step=3")
            || !async_exit.contains("post-async")
            || async_exit.contains("drop-async")
            || async_exit.contains("drop-mid")
            || !async_err.is_empty()
            || raw_after_resume != [true, false, true, false, true]
        {
            return Err(format!(
                "bad async resume: out={async_exit:?} err={async_err:?} raw={raw_after_resume:?}"
            ));
        }
        if after_frame != "step=3 keys=z" || !after_key.contains('z') {
            return Err(format!(
                "input did not resume: frame={after_frame:?} bytes={after_key:?}"
            ));
        }
        let expected_events = [
            "sync-body",
            "sync-done:7",
            "async-start",
            "async-end",
            "async-done:ok",
        ];
        if events != expected_events {
            return Err(format!(
                "expected events {expected_events:?}, got {events:?}"
            ));
        }
        Ok(())
    }

    verify(capture())
}

#[test]
fn non_interactive_and_detached_suspensions_skip_mode_changes() {
    fn app_view(slot: Rc<Cell<Option<App>>>) -> Element {
        let app = use_app();
        slot.set(Some(app));
        use_input(true, |_| {});
        rsx! { text { "pipe" } }
    }
    let raw_log = Rc::new(RefCell::new(Vec::<bool>::new()));
    let tracker = raw_log.clone();
    let slot = Rc::new(Cell::new(None));
    let mut bytes = Vec::new();
    let mut renderer = Renderer::mount_with_streams(
        VirtualDom::new_with_props(app_view, slot.clone()),
        &mut bytes,
        InputStream::with_raw_mode(io::empty(), move |on| {
            tracker.borrow_mut().push(on);
            Ok(())
        }),
        io::sink(),
        Options {
            interactive: false,
            stdout_is_tty: false,
            screen_reader: false,
            ..Options::default()
        },
    )
    .unwrap();
    let app = slot.take().unwrap();
    let ran = Rc::new(Cell::new(false));
    let mark = ran.clone();
    let mut future = app.suspend_terminal(move || {
        mark.set(true);
        99
    });
    renderer.render().unwrap();
    assert!(ran.get());
    assert_eq!(*raw_log.borrow(), [true]);
    let outcome = Pin::new(&mut future).poll(&mut Context::from_waker(Waker::noop()));
    assert!(matches!(outcome, Poll::Ready(Ok(99))));
    renderer.unmount().unwrap();
    assert_eq!(*raw_log.borrow(), [true, false]);
    assert_eq!(String::from_utf8(bytes).unwrap(), "pipe\n");

    let mut after = app.suspend_terminal(|| 123);
    let detached = Pin::new(&mut after).poll(&mut Context::from_waker(Waker::noop()));
    assert!(matches!(detached, Poll::Ready(Ok(123))));
}

#[test]
fn sync_callback_panic_restores_terminal_modes() {
    fn view() -> Element {
        use_input(true, |_| {});
        rsx! { text { "alive" } }
    }
    let raw_log = Rc::new(RefCell::new(Vec::<bool>::new()));
    let tracker = raw_log.clone();
    let writer = CaptureWriter::default();
    let mut renderer = Renderer::mount_with_streams(
        VirtualDom::new(view),
        writer.clone(),
        InputStream::with_raw_mode(io::empty(), move |on| {
            tracker.borrow_mut().push(on);
            Ok(())
        }),
        io::sink(),
        Options {
            interactive: true,
            stdout_is_tty: true,
            alternate_screen: true,
            screen_reader: false,
            ..Options::default()
        },
    )
    .unwrap();
    let _ = writer.take();
    let result = catch_unwind(AssertUnwindSafe(|| {
        let _ = renderer.suspend(|| panic!("boom"));
    }));
    assert!(result.is_err());
    assert!(!renderer.is_suspended());
    assert_eq!(*raw_log.borrow(), [true, false, true]);
    let out = writer.take();
    assert!(out.contains("\x1b[?1049l"));
    assert!(out.contains("\x1b[?1049h"));
    assert!(out.contains("alive"));
    renderer.unmount().unwrap();
}
