use dioxus_ink::{prelude::*, runtime::App};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    io::{self, Read, Write},
    rc::Rc,
    task::{Poll, Waker},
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
struct Capture(Rc<RefCell<Vec<u8>>>);

impl Capture {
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

#[derive(Clone, Default)]
pub(super) struct ByteQueue(Rc<RefCell<VecDeque<u8>>>);

impl ByteQueue {
    pub(super) fn push(&self, text: &str) {
        self.0.borrow_mut().extend(text.as_bytes());
    }

    pub(super) fn read_all(&self) -> String {
        String::from_utf8(self.0.borrow_mut().drain(..).collect()).unwrap()
    }
}

impl Read for ByteQueue {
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

pub(super) fn json_str(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub(super) fn json_str_list(items: &[String]) -> String {
    let inner = items
        .iter()
        .map(|s| json_str(s))
        .collect::<Vec<_>>()
        .join(",");
    format!("[{inner}]")
}

fn extract_modes_json(bytes: &str) -> String {
    let mut kitty = Vec::new();
    let mut paste = Vec::new();
    let mut alt = Vec::new();
    let raw = bytes.as_bytes();
    let mut i = 0;
    while i + 2 < raw.len() {
        if raw[i] == 0x1b && raw[i + 1] == b'[' {
            if bytes[i + 2..].starts_with("?2004h") {
                paste.push("on".to_owned());
                i += 8;
                continue;
            }
            if bytes[i + 2..].starts_with("?2004l") {
                paste.push("off".to_owned());
                i += 8;
                continue;
            }
            if bytes[i + 2..].starts_with("?1049h") {
                alt.push("enter".to_owned());
                i += 8;
                continue;
            }
            if bytes[i + 2..].starts_with("?1049l") {
                alt.push("exit".to_owned());
                i += 8;
                continue;
            }
            if matches!(raw[i + 2], b'<' | b'>') {
                let mut end = i + 3;
                while end < raw.len() && raw[end].is_ascii_digit() {
                    end += 1;
                }
                if end < raw.len() && raw[end] == b'u' {
                    kitty.push(bytes[i + 2..end].to_owned());
                    i = end + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    format!(
        "{{\"kitty\":{},\"paste\":{},\"alt\":{}}}",
        json_str_list(&kitty),
        json_str_list(&paste),
        json_str_list(&alt),
    )
}

pub(super) fn snapshot_json(label: &str, raw: &[String], chunk: &str) -> String {
    format!(
        "{{\"label\":{},\"raw\":{},\"modes\":{}}}",
        json_str(label),
        json_str_list(raw),
        extract_modes_json(chunk),
    )
}

fn run_sync_alt() -> io::Result<String> {
    #[derive(Clone)]
    struct Shared {
        out: Capture,
        err: Capture,
        raw: Rc<RefCell<Vec<String>>>,
        events: Rc<RefCell<Vec<String>>>,
        chunks: Rc<RefCell<Vec<String>>>,
        snapshots: Rc<RefCell<Vec<String>>>,
        total_err: Rc<RefCell<String>>,
    }

    impl PartialEq for Shared {
        fn eq(&self, _: &Self) -> bool {
            true
        }
    }

    impl Shared {
        fn record(&self, label: &str) -> String {
            let chunk = self.out.take();
            self.total_err.borrow_mut().push_str(&self.err.take());
            self.chunks.borrow_mut().push(chunk.clone());
            self.snapshots
                .borrow_mut()
                .push(snapshot_json(label, &self.raw.borrow(), &chunk));
            chunk
        }
    }

    fn scene(shared: Shared) -> Element {
        let app = use_app();
        let stdout = use_stdout();
        let stderr = use_stderr();
        let mut step = use_signal(|| 0u32);
        let mut keys = use_signal(String::new);
        use_cursor(Some((2, 0)));
        use_paste(true, |_| {});
        let shared = shared.clone();
        use_input(true, move |key| {
            if key.input() == "s" {
                stdout.write("pre-sync\n");
                stderr.write("pre-err\n");
                let outer = shared.clone();
                spawn(async move {
                    let inner = outer.clone();
                    app.suspend_terminal(move || {
                        let entered = inner.record("during-sync");
                        inner
                            .events
                            .borrow_mut()
                            .push(format!("pre-seen:{}", entered.contains("pre-sync")));
                        inner.events.borrow_mut().push("sync-body".into());
                        stdout.write("drop-sync-out\n");
                        stderr.write("drop-sync-err\n");
                        app.log("drop-sync-log");
                        app.log_error("drop-sync-log-err");
                        step.set(1);
                        let leaked = inner.out.take().len() + inner.err.take().len();
                        inner
                            .events
                            .borrow_mut()
                            .push(format!("sync-leak:{leaked}"));
                    })
                    .await
                    .unwrap();
                    outer.events.borrow_mut().push("sync-after".into());
                    stdout.write("post-sync\n");
                });
                return;
            }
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
        out: Capture::default(),
        err: Capture::default(),
        raw: Rc::new(RefCell::new(Vec::new())),
        events: Rc::new(RefCell::new(Vec::new())),
        chunks: Rc::new(RefCell::new(Vec::new())),
        snapshots: Rc::new(RefCell::new(Vec::new())),
        total_err: Rc::new(RefCell::new(String::new())),
    };
    let raw_track = shared.raw.clone();
    let queue = ByteQueue::default();
    let options = Options {
        columns: 30,
        rows: 10,
        interactive: true,
        stdout_is_tty: true,
        alternate_screen: true,
        incremental: true,
        screen_reader: false,
        max_fps: 1000,
        ..Options::default()
    }
    .with_kitty_keyboard(
        KittyKeyboardOptions::enabled()
            .with_flags(KittyFlags::DISAMBIGUATE_ESCAPE_CODES | KittyFlags::REPORT_EVENT_TYPES),
    );
    let mut renderer = Renderer::mount_with_streams(
        VirtualDom::new_with_props(scene, shared.clone()),
        shared.out.clone(),
        InputStream::with_raw_mode(queue.clone(), move |on| {
            raw_track
                .borrow_mut()
                .push(if on { "on" } else { "off" }.into());
            Ok(())
        }),
        shared.err.clone(),
        options,
    )?;
    renderer.wait_until_render_flush()?;
    shared.record("mounted");

    queue.push("k");
    renderer.read_input()?;
    renderer.wait_until_render_flush()?;
    shared.record("after-k");

    queue.push("s");
    renderer.read_input()?;
    renderer.wait_until_render_flush()?;
    shared.record("resumed-sync");

    queue.push("m");
    renderer.read_input()?;
    renderer.wait_until_render_flush()?;
    shared.record("after-m");

    renderer.unmount()?;
    shared.record("unmount");

    Ok(format!(
        "{{\"events\":{},\"snapshots\":[{}],\"err\":{},\"chunks\":{}}}",
        json_str_list(&shared.events.borrow()),
        shared.snapshots.borrow().join(","),
        json_str(&shared.total_err.borrow()),
        json_str_list(&shared.chunks.borrow()),
    ))
}

fn run_async_inline() -> io::Result<String> {
    #[derive(Clone, Copy)]
    struct Controls {
        app: App,
        stdout: OutputStream,
        stderr: OutputStream,
        phase: Signal<&'static str>,
        paste_on: Signal<bool>,
    }

    #[derive(Clone)]
    struct Shared {
        out: Capture,
        err: Capture,
        raw: Rc<RefCell<Vec<String>>>,
        events: Rc<RefCell<Vec<String>>>,
        chunks: Rc<RefCell<Vec<String>>>,
        snapshots: Rc<RefCell<Vec<String>>>,
        gate: Gate,
        controls: Rc<Cell<Option<Controls>>>,
    }

    impl PartialEq for Shared {
        fn eq(&self, _: &Self) -> bool {
            true
        }
    }

    impl Shared {
        fn record(&self, label: &str) -> String {
            let chunk = self.out.take();
            self.chunks.borrow_mut().push(chunk.clone());
            self.snapshots
                .borrow_mut()
                .push(snapshot_json(label, &self.raw.borrow(), &chunk));
            chunk
        }
    }

    fn scene(shared: Shared) -> Element {
        let app = use_app();
        let stdout = use_stdout();
        let stderr = use_stderr();
        let mut phase = use_signal(|| "init");
        let mut keys = use_signal(String::new);
        let mut done = use_signal(|| false);
        let paste_on = use_signal(|| true);
        shared.controls.set(Some(Controls {
            app,
            stdout,
            stderr,
            phase,
            paste_on,
        }));
        use_cursor(Some((1, 0)));
        use_paste(paste_on(), |_| {});
        let shared = shared.clone();
        use_input(true, move |key| {
            if key.input() == "a" {
                let outer = shared.clone();
                let gate = shared.gate.clone();
                spawn(async move {
                    let inner = outer.clone();
                    app.suspend_terminal_async(move || async move {
                        inner.record("async-entered");
                        inner.events.borrow_mut().push("async-start".into());
                        stdout.write("drop-async-1\n");
                        stderr.write("drop-err-1\n");
                        app.log("drop-async-log-1");
                        phase.set("mid");
                        gate.wait().await;
                        inner.events.borrow_mut().push("async-end".into());
                        stdout.write("drop-async-3\n");
                        phase.set("final");
                    })
                    .await
                    .unwrap();
                    outer.events.borrow_mut().push("async-after".into());
                    stdout.write("after-async\n");
                    done.set(true);
                });
                return;
            }
            keys.write().push_str(key.input());
        });
        rsx! { text { "phase={phase} keys={keys} done={done}" } }
    }

    let shared = Shared {
        out: Capture::default(),
        err: Capture::default(),
        raw: Rc::new(RefCell::new(Vec::new())),
        events: Rc::new(RefCell::new(Vec::new())),
        chunks: Rc::new(RefCell::new(Vec::new())),
        snapshots: Rc::new(RefCell::new(Vec::new())),
        gate: Gate::default(),
        controls: Rc::new(Cell::new(None)),
    };
    let raw_track = shared.raw.clone();
    let queue = ByteQueue::default();
    let options = Options {
        columns: 30,
        rows: 10,
        interactive: true,
        stdout_is_tty: true,
        alternate_screen: false,
        incremental: false,
        screen_reader: false,
        max_fps: 1000,
        ..Options::default()
    }
    .with_kitty_keyboard(
        KittyKeyboardOptions::enabled().with_flags(KittyFlags::DISAMBIGUATE_ESCAPE_CODES),
    );
    let mut renderer = Renderer::mount_with_streams(
        VirtualDom::new_with_props(scene, shared.clone()),
        shared.out.clone(),
        InputStream::with_raw_mode(queue.clone(), move |on| {
            raw_track
                .borrow_mut()
                .push(if on { "on" } else { "off" }.into());
            Ok(())
        }),
        shared.err.clone(),
        options,
    )?;
    renderer.wait_until_render_flush()?;
    shared.record("mounted");

    queue.push("a");
    renderer.read_input()?;
    renderer.wait_until_render_flush()?;

    queue.push("x");
    let consumed = renderer.read_input()?;
    assert!(!consumed);
    let child_read = queue.read_all();
    shared
        .events
        .borrow_mut()
        .push(format!("child:{child_read}"));

    let mut controls = shared.controls.get().unwrap();
    controls.stdout.write("drop-async-2\n");
    controls.stderr.write("drop-err-2\n");
    controls.app.log("drop-async-log-2");
    controls.app.log_error("drop-err-log-2");
    controls.paste_on.set(false);
    controls.phase.set("late");
    renderer.wait_until_render_flush()?;
    let mid_out = shared.out.take();
    let mid_err = shared.err.take();
    shared
        .events
        .borrow_mut()
        .push(format!("mid-leak:{}:{}", mid_out.len(), mid_err.len()));

    shared.gate.resolve();
    renderer.wait_until_render_flush()?;
    shared.record("resumed-async");

    queue.push("z");
    renderer.read_input()?;
    renderer.wait_until_render_flush()?;
    shared.record("after-z");

    renderer.unmount()?;
    shared.record("unmount");

    let err = shared.err.take();
    Ok(format!(
        "{{\"events\":{},\"snapshots\":[{}],\"err\":{},\"chunks\":{}}}",
        json_str_list(&shared.events.borrow()),
        shared.snapshots.borrow().join(","),
        json_str(&err),
        json_str_list(&shared.chunks.borrow()),
    ))
}

fn run_non_interactive() -> io::Result<String> {
    #[derive(Clone)]
    struct Shared {
        raw: Rc<RefCell<Vec<String>>>,
        events: Rc<RefCell<Vec<String>>>,
        gate: Gate,
    }

    impl PartialEq for Shared {
        fn eq(&self, _: &Self) -> bool {
            true
        }
    }

    fn scene(shared: Shared) -> Element {
        let app = use_app();
        let stdout = use_stdout();
        let mut step = use_signal(|| 0u32);
        let mut started = use_signal(|| false);
        use_input(true, |_| {});
        use_paste(true, |_| {});
        let shared = shared.clone();
        use_effect(move || {
            if !started() {
                started.set(true);
                let outer = shared.clone();
                spawn(async move {
                    let sync_shared = outer.clone();
                    app.suspend_terminal(move || {
                        sync_shared
                            .events
                            .borrow_mut()
                            .push(format!("pipe-sync:{}", sync_shared.raw.borrow().join(",")));
                        stdout.write("pipe-sync\n");
                        step.set(1);
                    })
                    .await
                    .unwrap();
                    let async_shared = outer.clone();
                    let gate = outer.gate.clone();
                    app.suspend_terminal_async(move || async move {
                        async_shared.events.borrow_mut().push(format!(
                            "pipe-async-start:{}",
                            async_shared.raw.borrow().join(",")
                        ));
                        stdout.write("pipe-async\n");
                        gate.wait().await;
                        step.set(2);
                        async_shared.events.borrow_mut().push(format!(
                            "pipe-async-end:{}",
                            async_shared.raw.borrow().join(",")
                        ));
                    })
                    .await
                    .unwrap();
                    outer.events.borrow_mut().push("pipe-done".into());
                });
            }
        });
        rsx! { text { "step={step}" } }
    }

    let shared = Shared {
        raw: Rc::new(RefCell::new(Vec::new())),
        events: Rc::new(RefCell::new(Vec::new())),
        gate: Gate::default(),
    };
    let raw_track = shared.raw.clone();
    let out = Capture::default();
    let err = Capture::default();
    let options = Options {
        columns: 30,
        rows: 10,
        interactive: false,
        stdout_is_tty: false,
        screen_reader: false,
        ..Options::default()
    };
    let mut renderer = Renderer::mount_with_streams(
        VirtualDom::new_with_props(scene, shared.clone()),
        out.clone(),
        InputStream::with_raw_mode(io::empty(), move |on| {
            raw_track
                .borrow_mut()
                .push(if on { "on" } else { "off" }.into());
            Ok(())
        }),
        err.clone(),
        options,
    )?;
    renderer.wait_until_render_flush()?;
    shared.gate.resolve();
    renderer.wait_until_render_flush()?;
    let raw_before = shared.raw.borrow().clone();
    renderer.unmount()?;
    let raw_after = shared.raw.borrow().clone();
    Ok(format!(
        "{{\"events\":{},\"rawBeforeUnmount\":{},\"rawAfterUnmount\":{},\"out\":{},\"err\":{}}}",
        json_str_list(&shared.events.borrow()),
        json_str_list(&raw_before),
        json_str_list(&raw_after),
        json_str(&out.take()),
        json_str(&err.take()),
    ))
}

fn run_reader_suspend() -> io::Result<String> {
    #[derive(Clone)]
    struct Shared {
        events: Rc<RefCell<Vec<String>>>,
        gate: Gate,
        app: Rc<Cell<Option<App>>>,
        stdout: Rc<Cell<Option<OutputStream>>>,
        step: Rc<Cell<Option<Signal<u32>>>>,
    }

    impl PartialEq for Shared {
        fn eq(&self, _: &Self) -> bool {
            true
        }
    }

    fn scene(shared: Shared) -> Element {
        let app = use_app();
        let stdout = use_stdout();
        let step = use_signal(|| 0u32);
        shared.app.set(Some(app));
        shared.stdout.set(Some(stdout));
        shared.step.set(Some(step));
        rsx! { text { "spoken {step}" } }
    }

    let shared = Shared {
        events: Rc::new(RefCell::new(Vec::new())),
        gate: Gate::default(),
        app: Rc::new(Cell::new(None)),
        stdout: Rc::new(Cell::new(None)),
        step: Rc::new(Cell::new(None)),
    };
    let out = Capture::default();
    let options = Options {
        columns: 30,
        rows: 10,
        interactive: true,
        stdout_is_tty: true,
        screen_reader: true,
        ..Options::default()
    };
    let mut renderer = Renderer::mount(
        VirtualDom::new_with_props(scene, shared.clone()),
        out.clone(),
        options,
    )?;
    renderer.wait_until_render_flush()?;
    let mounted = out.take();

    let app = shared.app.get().unwrap();
    let stdout = shared.stdout.get().unwrap();
    let mut step = shared.step.get().unwrap();
    let events = shared.events.clone();
    let gate = shared.gate.clone();
    renderer.dom.in_scope(ScopeId::ROOT, || {
        spawn(async move {
            let inner_events = events.clone();
            app.suspend_terminal_async(move || async move {
                inner_events.borrow_mut().push("reader-start".into());
                stdout.write("drop-reader\n");
                step.set(1);
                gate.wait().await;
                inner_events.borrow_mut().push("reader-end".into());
            })
            .await
            .unwrap();
            events.borrow_mut().push("reader-after".into());
        });
    });
    renderer.wait_until_render_flush()?;
    let entered = out.take();
    renderer.wait_until_render_flush()?;
    let mid = out.take();
    shared.gate.resolve();
    renderer.wait_until_render_flush()?;
    let resumed = out.take();
    renderer.unmount()?;

    Ok(format!(
        "{{\"events\":{},\"mountedContainsSpoken0\":{},\"enteredHasShowCursor\":{},\"midEmpty\":{},\"resumedContainsSpoken1\":{},\"resumedHasDropped\":{}}}",
        json_str_list(&shared.events.borrow()),
        mounted.contains("spoken 0"),
        entered.contains("\x1b[?25h"),
        mid.is_empty(),
        resumed.contains("spoken 1"),
        resumed.contains("drop-reader"),
    ))
}

pub(super) fn run() -> io::Result<()> {
    let payload = format!(
        "{{\"syncAlt\":{},\"asyncInline\":{},\"nonInteractive\":{},\"reader\":{}}}",
        run_sync_alt()?,
        run_async_inline()?,
        run_non_interactive()?,
        run_reader_suspend()?,
    );
    io::stdout().write_all(payload.as_bytes())
}
