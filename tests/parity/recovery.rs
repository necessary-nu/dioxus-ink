use super::suspend::{ByteQueue, Gate, json_str, json_str_list, snapshot_json};
use dioxus_tui::{prelude::*, runtime::App};
use std::{
    cell::{Cell, RefCell},
    future::Future,
    io::{self, Write},
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

#[derive(Clone, Default)]
struct FaultCapture {
    bytes: Rc<RefCell<Vec<u8>>>,
    fail_next: Rc<Cell<bool>>,
    fail_all: Rc<Cell<bool>>,
}

impl FaultCapture {
    fn take(&self) -> String {
        String::from_utf8(std::mem::take(&mut *self.bytes.borrow_mut())).unwrap()
    }
}

impl Write for FaultCapture {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.fail_all.get() {
            return Err(io::Error::other("closed-stdout"));
        }
        if self.fail_next.replace(false) {
            return Err(io::Error::other("suspend-write-failed"));
        }
        self.bytes.borrow_mut().extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.fail_all.get() {
            return Err(io::Error::other("closed-stdout"));
        }
        Ok(())
    }
}

#[derive(Clone, Default)]
struct RawTrack {
    transitions: Rc<RefCell<Vec<String>>>,
    is_raw: Rc<Cell<bool>>,
    fail_disable_once: Rc<Cell<bool>>,
    fail_enable_once: Rc<Cell<bool>>,
}

impl RawTrack {
    fn stream(&self, queue: ByteQueue) -> InputStream {
        let transitions = self.transitions.clone();
        let is_raw = self.is_raw.clone();
        let fail_disable = self.fail_disable_once.clone();
        let fail_enable = self.fail_enable_once.clone();
        InputStream::with_raw_mode(queue, move |on| {
            if !on && fail_disable.replace(false) {
                transitions.borrow_mut().push("off:err".into());
                return Err(io::Error::other("pause-raw-failed"));
            }
            if on && fail_enable.replace(false) {
                transitions.borrow_mut().push("on:err".into());
                return Err(io::Error::other("resume-raw-failed"));
            }
            is_raw.set(on);
            transitions
                .borrow_mut()
                .push(if on { "on" } else { "off" }.into());
            Ok(())
        })
    }
}

fn poll_now<F: Future + Unpin>(future: &mut F) -> Poll<F::Output> {
    Pin::new(future).poll(&mut Context::from_waker(Waker::noop()))
}

fn run_sync_callback_error() -> io::Result<String> {
    #[derive(Clone, Copy)]
    struct Controls {
        app: App,
        stdout: OutputStream,
        stderr: OutputStream,
        step: Signal<u32>,
    }

    #[derive(Clone)]
    struct Shared {
        out: FaultCapture,
        err: FaultCapture,
        raw: RawTrack,
        chunks: Rc<RefCell<Vec<String>>>,
        snapshots: Rc<RefCell<Vec<String>>>,
        controls: Rc<Cell<Option<Controls>>>,
    }

    impl PartialEq for Shared {
        fn eq(&self, _: &Self) -> bool {
            true
        }
    }

    impl Shared {
        fn record(&self, label: &str) {
            let chunk = self.out.take();
            self.chunks.borrow_mut().push(chunk.clone());
            self.snapshots.borrow_mut().push(snapshot_json(
                label,
                &self.raw.transitions.borrow(),
                &chunk,
            ));
        }
    }

    fn scene(shared: Shared) -> Element {
        let app = use_app();
        let stdout = use_stdout();
        let stderr = use_stderr();
        let step = use_signal(|| 0u32);
        let mut keys = use_signal(String::new);
        shared.controls.set(Some(Controls {
            app,
            stdout,
            stderr,
            step,
        }));
        use_cursor(Some((2, 0)));
        use_paste(true, |_| {});
        use_input(true, move |key| {
            keys.write().push_str(key.input());
        });
        rsx! {
            column {
                permanent { text { key: "hist0", "hist0" } }
                text { "step={step} keys={keys}" }
            }
        }
    }

    let shared = Shared {
        out: FaultCapture::default(),
        err: FaultCapture::default(),
        raw: RawTrack::default(),
        chunks: Rc::new(RefCell::new(Vec::new())),
        snapshots: Rc::new(RefCell::new(Vec::new())),
        controls: Rc::new(Cell::new(None)),
    };
    let queue = ByteQueue::default();
    let options = Options {
        columns: 30,
        rows: 10,
        interactive: true,
        stdout_is_tty: true,
        alternate_screen: true,
        incremental: true,
        screen_reader: false,
        patch_console: false,
        max_fps: 1000,
        ..Options::default()
    }
    .with_kitty_keyboard(
        KittyKeyboardOptions::enabled().with_flags(KittyFlags::DISAMBIGUATE_ESCAPE_CODES),
    );
    let mut renderer = Renderer::mount_with_streams(
        VirtualDom::new_with_props(scene, shared.clone()),
        shared.out.clone(),
        shared.raw.stream(queue.clone()),
        shared.err.clone(),
        options,
    )?;
    renderer.wait_until_render_flush()?;
    shared.record("mounted");

    let mut controls = shared.controls.get().unwrap();
    let inner = shared.clone();
    let mut fail_fut = controls.app.suspend_terminal(move || {
        inner.record("during-fail");
        controls.stdout.write("drop-sync-out\n");
        controls.stderr.write("drop-sync-err\n");
        controls.step.set(1);
        Err::<(), &'static str>("sync-boom")
    });
    renderer.wait_until_render_flush()?;
    let error = match poll_now(&mut fail_fut) {
        Poll::Ready(Ok(Err(msg))) => msg.to_owned(),
        other => panic!("unexpected sync error outcome: {other:?}"),
    };
    let is_raw_after_fail = shared.raw.is_raw.get();
    controls.stdout.write("post-sync\n");
    renderer.wait_until_render_flush()?;
    shared.record("after-fail");

    queue.push("k");
    renderer.read_input()?;
    renderer.wait_until_render_flush()?;
    shared.record("after-k");

    let mut follow_fut = controls.app.suspend_terminal(move || {
        controls.step.set(2);
    });
    renderer.wait_until_render_flush()?;
    assert!(matches!(poll_now(&mut follow_fut), Poll::Ready(Ok(()))));
    shared.record("after-followup");

    renderer.unmount()?;
    shared.record("unmount");

    Ok(format!(
        "{{\"error\":{},\"isRawAfterFail\":{},\"isRawAfterUnmount\":{},\"err\":{},\"snapshots\":[{}],\"chunks\":{}}}",
        json_str(&error),
        is_raw_after_fail,
        shared.raw.is_raw.get(),
        json_str(&shared.err.take()),
        shared.snapshots.borrow().join(","),
        json_str_list(&shared.chunks.borrow()),
    ))
}

fn run_async_callback_error() -> io::Result<String> {
    #[derive(Clone, Copy)]
    struct Controls {
        app: App,
        stdout: OutputStream,
        stderr: OutputStream,
        phase: Signal<&'static str>,
    }

    #[derive(Clone)]
    struct Shared {
        out: FaultCapture,
        err: FaultCapture,
        raw: RawTrack,
        gate: Gate,
        chunks: Rc<RefCell<Vec<String>>>,
        snapshots: Rc<RefCell<Vec<String>>>,
        controls: Rc<Cell<Option<Controls>>>,
    }

    impl PartialEq for Shared {
        fn eq(&self, _: &Self) -> bool {
            true
        }
    }

    impl Shared {
        fn record(&self, label: &str) {
            let chunk = self.out.take();
            self.chunks.borrow_mut().push(chunk.clone());
            self.snapshots.borrow_mut().push(snapshot_json(
                label,
                &self.raw.transitions.borrow(),
                &chunk,
            ));
        }
    }

    fn scene(shared: Shared) -> Element {
        let app = use_app();
        let stdout = use_stdout();
        let stderr = use_stderr();
        let phase = use_signal(|| "init");
        let mut keys = use_signal(String::new);
        shared.controls.set(Some(Controls {
            app,
            stdout,
            stderr,
            phase,
        }));
        use_cursor(Some((1, 0)));
        use_paste(true, |_| {});
        use_input(true, move |key| {
            keys.write().push_str(key.input());
        });
        rsx! { text { "phase={phase} keys={keys}" } }
    }

    let shared = Shared {
        out: FaultCapture::default(),
        err: FaultCapture::default(),
        raw: RawTrack::default(),
        gate: Gate::default(),
        chunks: Rc::new(RefCell::new(Vec::new())),
        snapshots: Rc::new(RefCell::new(Vec::new())),
        controls: Rc::new(Cell::new(None)),
    };
    let queue = ByteQueue::default();
    let options = Options {
        columns: 30,
        rows: 10,
        interactive: true,
        stdout_is_tty: true,
        alternate_screen: false,
        screen_reader: false,
        patch_console: false,
        max_fps: 1000,
        ..Options::default()
    }
    .with_kitty_keyboard(
        KittyKeyboardOptions::enabled().with_flags(KittyFlags::DISAMBIGUATE_ESCAPE_CODES),
    );
    let mut renderer = Renderer::mount_with_streams(
        VirtualDom::new_with_props(scene, shared.clone()),
        shared.out.clone(),
        shared.raw.stream(queue.clone()),
        shared.err.clone(),
        options,
    )?;
    renderer.wait_until_render_flush()?;
    shared.record("mounted");

    let mut controls = shared.controls.get().unwrap();
    let inner = shared.clone();
    let gate = shared.gate.clone();
    let mut fail_fut = controls.app.suspend_terminal_async(move || async move {
        inner.record("async-entered");
        controls.stdout.write("drop-async-out\n");
        controls.stderr.write("drop-async-err\n");
        controls.phase.set("mid");
        gate.wait().await;
        controls.phase.set("failed");
        Err::<(), &'static str>("async-boom")
    });
    renderer.wait_until_render_flush()?;

    queue.push("x");
    assert!(!renderer.read_input()?);
    let child_read = queue.read_all();
    renderer.wait_until_render_flush()?;
    let mid_leak = format!("{}:{}", shared.out.take().len(), shared.err.take().len());

    shared.gate.resolve();
    renderer.wait_until_render_flush()?;
    let error = match poll_now(&mut fail_fut) {
        Poll::Ready(Ok(Err(msg))) => msg.to_owned(),
        other => panic!("unexpected async error outcome: {other:?}"),
    };
    let is_raw_after_fail = shared.raw.is_raw.get();
    controls.stdout.write("post-async\n");
    renderer.wait_until_render_flush()?;
    shared.record("after-async-fail");

    queue.push("z");
    renderer.read_input()?;
    renderer.wait_until_render_flush()?;
    shared.record("after-z");

    let mut follow_fut = controls.app.suspend_terminal(move || {
        controls.phase.set("ok");
    });
    renderer.wait_until_render_flush()?;
    assert!(matches!(poll_now(&mut follow_fut), Poll::Ready(Ok(()))));
    shared.record("after-followup");

    renderer.unmount()?;
    shared.record("unmount");

    Ok(format!(
        "{{\"error\":{},\"childRead\":{},\"midLeak\":{},\"isRawAfterFail\":{},\"isRawAfterUnmount\":{},\"err\":{},\"snapshots\":[{}],\"chunks\":{}}}",
        json_str(&error),
        json_str(&child_read),
        json_str(&mid_leak),
        is_raw_after_fail,
        shared.raw.is_raw.get(),
        json_str(&shared.err.take()),
        shared.snapshots.borrow().join(","),
        json_str_list(&shared.chunks.borrow()),
    ))
}

#[derive(Clone, Copy)]
struct InlineControls {
    app: App,
    step: Signal<u32>,
}

fn inline_scene(slot: Rc<Cell<Option<InlineControls>>>) -> Element {
    let app = use_app();
    let step = use_signal(|| 0u32);
    let mut keys = use_signal(String::new);
    slot.set(Some(InlineControls { app, step }));
    use_cursor(Some((1, 0)));
    use_paste(true, |_| {});
    use_input(true, move |key| {
        keys.write().push_str(key.input());
    });
    rsx! { text { "step={step} keys={keys}" } }
}

fn run_begin_suspend_raw_fail() -> io::Result<String> {
    let out = FaultCapture::default();
    let raw = RawTrack::default();
    let queue = ByteQueue::default();
    let slot = Rc::new(Cell::new(None));
    let mut chunks = Vec::new();
    let options = Options {
        columns: 30,
        rows: 10,
        interactive: true,
        stdout_is_tty: true,
        alternate_screen: false,
        screen_reader: false,
        patch_console: false,
        max_fps: 1000,
        ..Options::default()
    };
    let mut renderer = Renderer::mount_with_streams(
        VirtualDom::new_with_props(inline_scene, slot.clone()),
        out.clone(),
        raw.stream(queue.clone()),
        io::sink(),
        options,
    )?;
    renderer.wait_until_render_flush()?;
    chunks.push(out.take());

    let mut controls = slot.get().unwrap();
    let body_ran = Rc::new(Cell::new(false));
    let ran_flag = body_ran.clone();
    raw.fail_disable_once.set(true);
    let mut fail_fut = controls.app.suspend_terminal(move || {
        ran_flag.set(true);
    });
    renderer.wait_until_render_flush()?;
    let error = match poll_now(&mut fail_fut) {
        Poll::Ready(Err(err)) => err.to_string(),
        other => panic!("expected begin raw fail error, got {other:?}"),
    };
    let is_raw_after_fail = raw.is_raw.get();
    let raw_after_fail = raw.transitions.borrow().clone();

    controls.step.set(1);
    renderer.wait_until_render_flush()?;
    chunks.push(out.take());

    queue.push("a");
    renderer.read_input()?;
    renderer.wait_until_render_flush()?;
    chunks.push(out.take());

    let mut follow_fut = controls.app.suspend_terminal(move || {
        controls.step.set(2);
    });
    renderer.wait_until_render_flush()?;
    assert!(matches!(poll_now(&mut follow_fut), Poll::Ready(Ok(()))));
    chunks.push(out.take());

    renderer.unmount()?;
    chunks.push(out.take());

    Ok(format!(
        "{{\"error\":{},\"bodyRan\":{},\"isRawAfterFail\":{},\"isRawAfterUnmount\":{},\"rawAfterFail\":{},\"rawAfterUnmount\":{},\"chunks\":{}}}",
        json_str(&error),
        body_ran.get(),
        is_raw_after_fail,
        raw.is_raw.get(),
        json_str_list(&raw_after_fail),
        json_str_list(&raw.transitions.borrow()),
        json_str_list(&chunks),
    ))
}

fn run_begin_suspend_write_fail() -> io::Result<String> {
    let out = FaultCapture::default();
    let raw = RawTrack::default();
    let queue = ByteQueue::default();
    let slot = Rc::new(Cell::new(None));
    let mut chunks = Vec::new();
    let options = Options {
        columns: 30,
        rows: 10,
        interactive: true,
        stdout_is_tty: true,
        alternate_screen: false,
        screen_reader: false,
        patch_console: false,
        max_fps: 1000,
        ..Options::default()
    };
    let mut renderer = Renderer::mount_with_streams(
        VirtualDom::new_with_props(inline_scene, slot.clone()),
        out.clone(),
        raw.stream(queue.clone()),
        io::sink(),
        options,
    )?;
    renderer.wait_until_render_flush()?;
    chunks.push(out.take());

    let mut controls = slot.get().unwrap();
    let body_ran = Rc::new(Cell::new(false));
    let ran_flag = body_ran.clone();
    out.fail_next.set(true);
    let mut fail_fut = controls.app.suspend_terminal(move || {
        ran_flag.set(true);
    });
    renderer.wait_until_render_flush()?;
    let error = match poll_now(&mut fail_fut) {
        Poll::Ready(Err(err)) => err.to_string(),
        other => panic!("expected begin write fail error, got {other:?}"),
    };
    let is_raw_after_fail = raw.is_raw.get();

    controls.step.set(1);
    renderer.wait_until_render_flush()?;
    chunks.push(out.take());

    queue.push("b");
    renderer.read_input()?;
    renderer.wait_until_render_flush()?;
    chunks.push(out.take());

    let mut follow_fut = controls.app.suspend_terminal(move || {
        controls.step.set(2);
    });
    renderer.wait_until_render_flush()?;
    assert!(matches!(poll_now(&mut follow_fut), Poll::Ready(Ok(()))));
    chunks.push(out.take());

    renderer.unmount()?;
    chunks.push(out.take());

    Ok(format!(
        "{{\"error\":{},\"bodyRan\":{},\"isRawAfterFail\":{},\"isRawAfterUnmount\":{},\"chunks\":{}}}",
        json_str(&error),
        body_ran.get(),
        is_raw_after_fail,
        raw.is_raw.get(),
        json_str_list(&chunks),
    ))
}

fn run_end_suspend_raw_fail() -> io::Result<String> {
    fn no_paste_scene(slot: Rc<Cell<Option<InlineControls>>>) -> Element {
        let app = use_app();
        let step = use_signal(|| 0u32);
        let mut keys = use_signal(String::new);
        slot.set(Some(InlineControls { app, step }));
        use_cursor(Some((1, 0)));
        use_input(true, move |key| {
            keys.write().push_str(key.input());
        });
        rsx! { text { "step={step} keys={keys}" } }
    }

    let out = FaultCapture::default();
    let raw = RawTrack::default();
    let queue = ByteQueue::default();
    let slot = Rc::new(Cell::new(None));
    let mut chunks = Vec::new();
    let options = Options {
        columns: 30,
        rows: 10,
        interactive: true,
        stdout_is_tty: true,
        alternate_screen: false,
        screen_reader: false,
        patch_console: false,
        max_fps: 1000,
        ..Options::default()
    };
    let mut renderer = Renderer::mount_with_streams(
        VirtualDom::new_with_props(no_paste_scene, slot.clone()),
        out.clone(),
        raw.stream(queue.clone()),
        io::sink(),
        options,
    )?;
    renderer.wait_until_render_flush()?;
    chunks.push(out.take());

    let mut controls = slot.get().unwrap();
    let mut manual_fut = controls.app.suspend_terminal_manual();
    renderer.wait_until_render_flush()?;
    let handle = match poll_now(&mut manual_fut) {
        Poll::Ready(Ok(h)) => h,
        other => panic!("expected manual handle, got {other:?}"),
    };
    let is_raw_while_suspended = raw.is_raw.get();
    chunks.push(out.take());

    raw.fail_enable_once.set(true);
    controls.step.set(1);
    let mut resume_fut = handle.resume();
    renderer.wait_until_render_flush()?;
    let error = match poll_now(&mut resume_fut) {
        Poll::Ready(Err(err)) => err.to_string(),
        other => panic!("expected end raw fail error, got {other:?}"),
    };
    let is_raw_after_fail = raw.is_raw.get();

    controls.step.set(2);
    renderer.wait_until_render_flush()?;
    chunks.push(out.take());

    let mut follow_fut = controls.app.suspend_terminal(move || {
        controls.step.set(3);
    });
    renderer.wait_until_render_flush()?;
    assert!(matches!(poll_now(&mut follow_fut), Poll::Ready(Ok(()))));
    let is_raw_after_followup = raw.is_raw.get();
    chunks.push(out.take());

    queue.push("c");
    renderer.read_input()?;
    renderer.wait_until_render_flush()?;
    chunks.push(out.take());

    renderer.unmount()?;
    chunks.push(out.take());

    Ok(format!(
        "{{\"error\":{},\"isRawWhileSuspended\":{},\"isRawAfterFail\":{},\"isRawAfterFollowup\":{},\"isRawAfterUnmount\":{},\"chunks\":{}}}",
        json_str(&error),
        is_raw_while_suspended,
        is_raw_after_fail,
        is_raw_after_followup,
        raw.is_raw.get(),
        json_str_list(&chunks),
    ))
}

fn run_end_suspend_write_fail() -> io::Result<String> {
    fn alt_scene(slot: Rc<Cell<Option<InlineControls>>>) -> Element {
        let app = use_app();
        let step = use_signal(|| 0u32);
        let mut keys = use_signal(String::new);
        slot.set(Some(InlineControls { app, step }));
        use_cursor(Some((2, 0)));
        use_paste(true, |_| {});
        use_input(true, move |key| {
            keys.write().push_str(key.input());
        });
        rsx! {
            column {
                permanent { text { key: "hist0", "hist0" } }
                text { "step={step} keys={keys}" }
            }
        }
    }

    let out = FaultCapture::default();
    let raw = RawTrack::default();
    let queue = ByteQueue::default();
    let slot = Rc::new(Cell::new(None));
    let chunks = Rc::new(RefCell::new(Vec::new()));
    let options = Options {
        columns: 30,
        rows: 10,
        interactive: true,
        stdout_is_tty: true,
        alternate_screen: true,
        screen_reader: false,
        patch_console: false,
        max_fps: 1000,
        ..Options::default()
    }
    .with_kitty_keyboard(
        KittyKeyboardOptions::enabled().with_flags(KittyFlags::DISAMBIGUATE_ESCAPE_CODES),
    );
    let mut renderer = Renderer::mount_with_streams(
        VirtualDom::new_with_props(alt_scene, slot.clone()),
        out.clone(),
        raw.stream(queue.clone()),
        io::sink(),
        options,
    )?;
    renderer.wait_until_render_flush()?;
    chunks.borrow_mut().push(out.take());

    let mut controls = slot.get().unwrap();
    let out_inner = out.clone();
    let chunks_inner = chunks.clone();
    let mut fail_fut = controls.app.suspend_terminal(move || {
        chunks_inner.borrow_mut().push(out_inner.take());
        out_inner.fail_all.set(true);
        controls.step.set(1);
        Err::<(), &'static str>("cb-boom")
    });
    let _ = renderer.render();
    let error = match poll_now(&mut fail_fut) {
        Poll::Ready(Ok(Err(msg))) => msg.to_owned(),
        other => panic!("expected unmasked callback error, got {other:?}"),
    };
    let is_raw_after_fail = raw.is_raw.get();
    out.fail_all.set(false);

    controls.step.set(2);
    renderer.wait_until_render_flush()?;
    queue.push("d");
    renderer.read_input()?;
    renderer.wait_until_render_flush()?;
    chunks.borrow_mut().push(out.take());

    let mut follow_fut = controls.app.suspend_terminal(move || {
        controls.step.set(3);
    });
    renderer.wait_until_render_flush()?;
    assert!(matches!(poll_now(&mut follow_fut), Poll::Ready(Ok(()))));
    chunks.borrow_mut().push(out.take());

    renderer.unmount()?;
    chunks.borrow_mut().push(out.take());

    Ok(format!(
        "{{\"error\":{},\"isRawAfterFail\":{},\"isRawAfterUnmount\":{},\"chunks\":{}}}",
        json_str(&error),
        is_raw_after_fail,
        raw.is_raw.get(),
        json_str_list(&chunks.borrow()),
    ))
}

pub(super) fn run() -> io::Result<()> {
    let payload = format!(
        "{{\"syncCallbackError\":{},\"asyncCallbackError\":{},\"beginSuspendRawFail\":{},\"beginSuspendWriteFail\":{},\"endSuspendRawFail\":{},\"endSuspendWriteFail\":{}}}",
        run_sync_callback_error()?,
        run_async_callback_error()?,
        run_begin_suspend_raw_fail()?,
        run_begin_suspend_write_fail()?,
        run_end_suspend_raw_fail()?,
        run_end_suspend_write_fail()?,
    );
    io::stdout().write_all(payload.as_bytes())
}
