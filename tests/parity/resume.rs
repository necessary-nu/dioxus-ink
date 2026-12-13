use super::suspend::{ByteQueue, Gate, json_str, json_str_list, snapshot_json};
use dioxus_ink::{prelude::*, runtime::App};
use std::{
    cell::{Cell, RefCell},
    future::Future,
    io::{self, Write},
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

#[derive(Clone, Default)]
struct Capture {
    bytes: Rc<RefCell<Vec<u8>>>,
    hold_flush: Rc<Cell<bool>>,
    pending_flush: Rc<Cell<bool>>,
}

impl Capture {
    fn take(&self) -> String {
        String::from_utf8(std::mem::take(&mut *self.bytes.borrow_mut())).unwrap()
    }
}

impl Write for Capture {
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

fn poll_now<F: Future + Unpin>(future: &mut F) -> Poll<F::Output> {
    Pin::new(future).poll(&mut Context::from_waker(Waker::noop()))
}

fn run_manual_resume() -> io::Result<String> {
    #[derive(Clone, Copy)]
    struct Controls {
        app: App,
        stdout: OutputStream,
        stderr: OutputStream,
        step: Signal<u32>,
    }

    #[derive(Clone)]
    struct Shared {
        out: Capture,
        err: Capture,
        raw: Rc<RefCell<Vec<String>>>,
        events: Rc<RefCell<Vec<String>>>,
        nested_errors: Rc<RefCell<Vec<String>>>,
        chunks: Rc<RefCell<Vec<String>>>,
        snapshots: Rc<RefCell<Vec<String>>>,
        gate: Gate,
        controls: Rc<Cell<Option<Controls>>>,
        handle1: Rc<RefCell<Option<TerminalSuspension>>>,
        third_resume_bytes: Rc<Cell<isize>>,
        stale_resume_bytes: Rc<Cell<isize>>,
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
        out: Capture::default(),
        err: Capture::default(),
        raw: Rc::new(RefCell::new(Vec::new())),
        events: Rc::new(RefCell::new(Vec::new())),
        nested_errors: Rc::new(RefCell::new(Vec::new())),
        chunks: Rc::new(RefCell::new(Vec::new())),
        snapshots: Rc::new(RefCell::new(Vec::new())),
        gate: Gate::default(),
        controls: Rc::new(Cell::new(None)),
        handle1: Rc::new(RefCell::new(None)),
        third_resume_bytes: Rc::new(Cell::new(-1)),
        stale_resume_bytes: Rc::new(Cell::new(-1)),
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

    let mut controls = shared.controls.get().unwrap();
    let task_shared = shared.clone();
    renderer.dom.in_scope(ScopeId::ROOT, || {
        spawn(async move {
            let handle = controls.app.suspend_terminal_manual().await.unwrap();
            task_shared.record("entered");
            task_shared.events.borrow_mut().push("entered".into());
            task_shared.nested_errors.borrow_mut().push(
                controls
                    .app
                    .suspend_terminal_manual()
                    .await
                    .unwrap_err()
                    .to_string(),
            );
            task_shared.nested_errors.borrow_mut().push(
                controls
                    .app
                    .suspend_terminal(|| ())
                    .await
                    .unwrap_err()
                    .to_string(),
            );
            task_shared.nested_errors.borrow_mut().push(
                controls
                    .app
                    .suspend_terminal_async(|| async {})
                    .await
                    .unwrap_err()
                    .to_string(),
            );
            controls.stdout.write("drop-manual-out\n");
            controls.stderr.write("drop-manual-err\n");
            controls.step.set(1);
            task_shared.gate.wait().await;
            let first = handle.resume();
            let second = handle.resume();
            second.await.unwrap();
            task_shared.events.borrow_mut().push("second-done".into());
            first.await.unwrap();
            task_shared.events.borrow_mut().push("first-done".into());
            let before_third = task_shared.out.take();
            task_shared.chunks.borrow_mut().push(before_third);
            handle.resume().await.unwrap();
            task_shared
                .third_resume_bytes
                .set(task_shared.out.take().len() as isize);
            task_shared.events.borrow_mut().push("third-done".into());
            *task_shared.handle1.borrow_mut() = Some(handle);
            controls.stdout.write("post-manual\n");
            controls.step.set(2);
        });
    });
    renderer.wait_until_render_flush()?;

    queue.push("x");
    assert!(!renderer.read_input()?);
    let child_read = queue.read_all();
    renderer.wait_until_render_flush()?;
    let mid_leak = format!("{}:{}", shared.out.take().len(), shared.err.take().len());

    shared.out.hold_flush.set(true);
    shared.gate.resolve();
    renderer.render()?;
    let events_before_ack = shared.events.borrow().clone();
    shared.record("repaint-before-ack");

    shared.out.hold_flush.set(false);
    renderer.wait_until_render_flush()?;
    shared.record("after-first");

    queue.push("k");
    renderer.read_input()?;
    renderer.wait_until_render_flush()?;
    shared.record("after-k");

    let second_shared = shared.clone();
    renderer.dom.in_scope(ScopeId::ROOT, || {
        spawn(async move {
            let handle2 = controls.app.suspend_terminal_manual().await.unwrap();
            second_shared.record("second-entered");
            let raw_before_stale = second_shared.raw.borrow().len();
            let stale = second_shared.handle1.borrow_mut().take().unwrap();
            stale.resume().await.unwrap();
            second_shared
                .stale_resume_bytes
                .set(second_shared.out.take().len() as isize);
            let delta = second_shared.raw.borrow().len() - raw_before_stale;
            second_shared
                .events
                .borrow_mut()
                .push(format!("stale-raw-delta:{delta}"));
            handle2.resume().await.unwrap();
            second_shared.record("second-resumed");
        });
    });
    renderer.wait_until_render_flush()?;

    renderer.unmount()?;
    shared.record("unmount");

    let err = shared.err.take();
    Ok(format!(
        "{{\"events\":{},\"nestedErrors\":{},\"childRead\":{},\"midLeak\":{},\"eventsBeforeAck\":{},\"thirdResumeBytes\":{},\"staleResumeBytes\":{},\"snapshots\":[{}],\"err\":{},\"chunks\":{}}}",
        json_str_list(&shared.events.borrow()),
        json_str_list(&shared.nested_errors.borrow()),
        json_str(&child_read),
        json_str(&mid_leak),
        json_str_list(&events_before_ack),
        shared.third_resume_bytes.get(),
        shared.stale_resume_bytes.get(),
        shared.snapshots.borrow().join(","),
        json_str(&err),
        json_str_list(&shared.chunks.borrow()),
    ))
}

fn run_scope_dispose() -> io::Result<String> {
    #[derive(Clone, Copy)]
    struct Controls {
        app: App,
        stdout: OutputStream,
        step: Signal<u32>,
    }

    #[derive(Clone)]
    struct Shared {
        out: Capture,
        raw: Rc<RefCell<Vec<String>>>,
        events: Rc<RefCell<Vec<String>>>,
        chunks: Rc<RefCell<Vec<String>>>,
        snapshots: Rc<RefCell<Vec<String>>>,
        gate1: Gate,
        gate2: Gate,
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
        let step = use_signal(|| 0u32);
        let mut keys = use_signal(String::new);
        shared.controls.set(Some(Controls { app, stdout, step }));
        use_cursor(Some((1, 0)));
        use_paste(true, |_| {});
        use_input(true, move |key| {
            keys.write().push_str(key.input());
        });
        rsx! { text { "step={step} keys={keys}" } }
    }

    let shared = Shared {
        out: Capture::default(),
        raw: Rc::new(RefCell::new(Vec::new())),
        events: Rc::new(RefCell::new(Vec::new())),
        chunks: Rc::new(RefCell::new(Vec::new())),
        snapshots: Rc::new(RefCell::new(Vec::new())),
        gate1: Gate::default(),
        gate2: Gate::default(),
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
        io::sink(),
        options,
    )?;
    renderer.wait_until_render_flush()?;
    shared.record("mounted");

    let mut controls = shared.controls.get().unwrap();
    let task_shared = shared.clone();
    renderer.dom.in_scope(ScopeId::ROOT, || {
        spawn(async move {
            {
                let _suspension = controls.app.suspend_terminal_manual().await.unwrap();
                task_shared.record("scope1-entered");
                task_shared.events.borrow_mut().push("scope1-inside".into());
                controls.stdout.write("drop-scope1\n");
                controls.step.set(1);
                task_shared.gate1.wait().await;
            }
            controls.app.wait_until_render_flush().await;
            task_shared.events.borrow_mut().push("scope1-exited".into());
            task_shared.record("scope1-restored");
            controls.stdout.write("after-scope1\n");

            let err = async {
                let _suspension = controls.app.suspend_terminal_manual().await.unwrap();
                task_shared.record("scope2-entered");
                task_shared.events.borrow_mut().push("scope2-inside".into());
                controls.step.set(2);
                task_shared.gate2.wait().await;
                Err::<(), &'static str>("abort")
            }
            .await
            .unwrap_err();
            controls.app.wait_until_render_flush().await;
            task_shared
                .events
                .borrow_mut()
                .push(format!("caught:{err}"));
            task_shared.record("scope2-restored");
        });
    });
    renderer.wait_until_render_flush()?;

    shared.gate1.resolve();
    renderer.wait_until_render_flush()?;
    renderer.wait_until_render_flush()?;
    shared.gate2.resolve();
    renderer.wait_until_render_flush()?;
    renderer.wait_until_render_flush()?;

    queue.push("q");
    renderer.read_input()?;
    renderer.wait_until_render_flush()?;
    shared.record("after-q");

    renderer.unmount()?;
    shared.record("unmount");

    Ok(format!(
        "{{\"events\":{},\"snapshots\":[{}],\"chunks\":{}}}",
        json_str_list(&shared.events.borrow()),
        shared.snapshots.borrow().join(","),
        json_str_list(&shared.chunks.borrow()),
    ))
}

fn run_nested_and_edge_cases() -> io::Result<String> {
    fn view(slot: Rc<Cell<Option<App>>>) -> Element {
        let app = use_app();
        slot.set(Some(app));
        use_input(true, |_| {});
        rsx! { text { "edge" } }
    }

    let slot1 = Rc::new(Cell::new(None));
    let mut renderer1 = Renderer::mount_with_streams(
        VirtualDom::new_with_props(view, slot1.clone()),
        Capture::default(),
        InputStream::with_raw_mode(io::empty(), |_| Ok(())),
        io::sink(),
        Options {
            columns: 30,
            rows: 10,
            interactive: true,
            stdout_is_tty: true,
            screen_reader: false,
            ..Options::default()
        },
    )?;
    renderer1.wait_until_render_flush()?;
    let app1 = slot1.take().unwrap();

    let manual_inside_callback = Rc::new(RefCell::new(String::new()));
    let record = manual_inside_callback.clone();
    let mut cb_fut = app1.suspend_terminal_async(move || async move {
        let err = app1
            .suspend_terminal_manual()
            .await
            .unwrap_err()
            .to_string();
        *record.borrow_mut() = err;
    });
    renderer1.wait_until_render_flush()?;
    assert!(matches!(poll_now(&mut cb_fut), Poll::Ready(Ok(()))));

    let mut p1 = app1.suspend_terminal_manual();
    let mut p2 = app1.suspend_terminal_manual();
    renderer1.wait_until_render_flush()?;
    let handle = match poll_now(&mut p1) {
        Poll::Ready(Ok(h)) => h,
        _ => panic!("expected first simultaneous handle"),
    };
    let simultaneous_error = match poll_now(&mut p2) {
        Poll::Ready(Err(err)) => err.to_string(),
        _ => panic!("expected second simultaneous request to reject"),
    };
    let mut r = handle.resume();
    renderer1.wait_until_render_flush()?;
    assert!(matches!(poll_now(&mut r), Poll::Ready(Ok(()))));
    renderer1.unmount()?;

    let raw2 = Rc::new(RefCell::new(Vec::<String>::new()));
    let track2 = raw2.clone();
    let slot2 = Rc::new(Cell::new(None));
    let mut renderer2 = Renderer::mount_with_streams(
        VirtualDom::new_with_props(view, slot2.clone()),
        Capture::default(),
        InputStream::with_raw_mode(io::empty(), move |on| {
            track2
                .borrow_mut()
                .push(if on { "on" } else { "off" }.into());
            Ok(())
        }),
        io::sink(),
        Options {
            columns: 30,
            rows: 10,
            interactive: false,
            stdout_is_tty: false,
            screen_reader: false,
            ..Options::default()
        },
    )?;
    renderer2.wait_until_render_flush()?;
    let app2 = slot2.take().unwrap();
    let mut pf1 = app2.suspend_terminal_manual();
    let mut pf2 = app2.suspend_terminal_manual();
    renderer2.wait_until_render_flush()?;
    let pipe1 = match poll_now(&mut pf1) {
        Poll::Ready(Ok(h)) => h,
        _ => panic!("expected pipe handle 1"),
    };
    let pipe2 = match poll_now(&mut pf2) {
        Poll::Ready(Ok(h)) => h,
        _ => panic!("expected pipe handle 2"),
    };
    let pipe_raw_during = raw2.borrow().clone();
    let mut pr1 = pipe1.resume();
    assert!(matches!(poll_now(&mut pr1), Poll::Ready(Ok(()))));
    drop(pipe2);
    renderer2.unmount()?;
    let pipe_raw_after = raw2.borrow().clone();

    let raw3 = Rc::new(RefCell::new(Vec::<String>::new()));
    let is_raw3 = Rc::new(Cell::new(false));
    let track3 = raw3.clone();
    let track_flag3 = is_raw3.clone();
    let slot3 = Rc::new(Cell::new(None));
    let out3 = Capture::default();
    let mut renderer3 = Renderer::mount_with_streams(
        VirtualDom::new_with_props(view, slot3.clone()),
        out3.clone(),
        InputStream::with_raw_mode(io::empty(), move |on| {
            track_flag3.set(on);
            track3
                .borrow_mut()
                .push(if on { "on" } else { "off" }.into());
            Ok(())
        }),
        io::sink(),
        Options {
            columns: 30,
            rows: 10,
            interactive: true,
            stdout_is_tty: true,
            screen_reader: false,
            ..Options::default()
        },
    )?;
    renderer3.wait_until_render_flush()?;
    let app3 = slot3.take().unwrap();
    let mut hf = app3.suspend_terminal_manual();
    renderer3.wait_until_render_flush()?;
    let held = match poll_now(&mut hf) {
        Poll::Ready(Ok(h)) => h,
        _ => panic!("expected held handle"),
    };
    let is_raw_while_held = is_raw3.get();
    renderer3.unmount()?;
    let _ = out3.take();
    let is_raw_after_unmount = is_raw3.get();
    let raw_count_before_late = raw3.borrow().len();
    let mut late = held.resume();
    assert!(matches!(poll_now(&mut late), Poll::Ready(Ok(()))));
    let late_resume_bytes = out3.take().len();
    let late_resume_raw_delta = raw3.borrow().len() - raw_count_before_late;
    let is_raw_after_late_resume = is_raw3.get();

    Ok(format!(
        "{{\"manualInsideCallback\":{},\"simultaneousError\":{},\"pipeRawDuring\":{},\"pipeRawAfter\":{},\"isRawWhileHeld\":{},\"isRawAfterUnmount\":{},\"lateResumeBytes\":{},\"lateResumeRawDelta\":{},\"isRawAfterLateResume\":{}}}",
        json_str(&manual_inside_callback.borrow()),
        json_str(&simultaneous_error),
        json_str_list(&pipe_raw_during),
        json_str_list(&pipe_raw_after),
        is_raw_while_held,
        is_raw_after_unmount,
        late_resume_bytes,
        late_resume_raw_delta,
        is_raw_after_late_resume,
    ))
}

pub(super) fn run() -> io::Result<()> {
    let payload = format!(
        "{{\"manualResume\":{},\"scopeDispose\":{},\"edges\":{}}}",
        run_manual_resume()?,
        run_scope_dispose()?,
        run_nested_and_edge_cases()?,
    );
    io::stdout().write_all(payload.as_bytes())
}
