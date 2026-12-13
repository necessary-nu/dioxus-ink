use super::{
    tests::{CaptureWriter, Gate, SharedQueue},
    *,
};
use crate::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    task::{Context, Poll, Waker},
};

fn poll_now<F: Future + Unpin>(future: &mut F) -> Poll<F::Output> {
    Pin::new(future).poll(&mut Context::from_waker(Waker::noop()))
}

fn ready_ok<T: Unpin>(future: &mut SuspendFuture<T>) -> T {
    match poll_now(future) {
        Poll::Ready(Ok(value)) => value,
        Poll::Ready(Err(err)) => panic!("expected Ok, got Err({err})"),
        Poll::Pending => panic!("expected Ready(Ok), got Pending"),
    }
}

fn ready_err<T: Unpin>(future: &mut SuspendFuture<T>) -> String {
    match poll_now(future) {
        Poll::Ready(Err(err)) => err.to_string(),
        Poll::Ready(Ok(_)) => panic!("expected Err, got Ok"),
        Poll::Pending => panic!("expected Ready(Err), got Pending"),
    }
}

fn has_all(bytes: &str, needles: &[&str]) -> bool {
    needles.iter().all(|needle| bytes.contains(needle))
}

fn simple_app_view(slot: Rc<Cell<Option<App>>>) -> Element {
    let app = use_app();
    slot.set(Some(app));
    use_input(true, |_| {});
    rsx! { text { "ok" } }
}

fn mount_simple_session(
    interactive: bool,
    raw_log: Rc<RefCell<Vec<bool>>>,
) -> (Renderer<CaptureWriter>, CaptureWriter, App) {
    let slot = Rc::new(Cell::new(None));
    let writer = CaptureWriter::default();
    let renderer = Renderer::mount_with_streams(
        VirtualDom::new_with_props(simple_app_view, slot.clone()),
        writer.clone(),
        InputStream::with_raw_mode(io::empty(), move |on| {
            raw_log.borrow_mut().push(on);
            Ok(())
        }),
        io::sink(),
        Options {
            columns: 20,
            rows: 6,
            interactive,
            stdout_is_tty: interactive,
            screen_reader: false,
            ..Options::default()
        },
    )
    .unwrap();
    let app = slot.take().unwrap();
    (renderer, writer, app)
}

// [spec:dtui:req:ink.runtime.resume/test]
#[test]
fn manual_suspension_lifecycle_and_nesting() -> Result<(), String> {
    #[derive(Clone)]
    struct Hooks {
        app: Rc<Cell<Option<App>>>,
        show_child: Rc<Cell<Option<Signal<bool>>>>,
        step: Rc<Cell<Option<Signal<u32>>>>,
        gate: Gate,
        events: Rc<RefCell<Vec<String>>>,
        nested_errors: Rc<RefCell<Vec<String>>>,
    }

    impl PartialEq for Hooks {
        fn eq(&self, _: &Self) -> bool {
            true
        }
    }

    struct Trace {
        suspended_on_enter: bool,
        idle_on_enter: bool,
        enter_bytes: String,
        raw_after_enter: Vec<bool>,
        nested_errors: Vec<String>,
        host_nested: String,
        consumed_while_suspended: bool,
        child_bytes: String,
        mid_out: String,
        mid_err: String,
        suspended_after_gate: bool,
        events_before_ack: Vec<String>,
        repaint_bytes: String,
        after_ack: String,
        frame_after_ack: String,
        raw_after_resume: Vec<bool>,
        events: Vec<String>,
        stale_kept_suspended: bool,
        stale_bytes: String,
        stale_raw_delta: usize,
        resumed_second: bool,
        drop_was_resumed: bool,
        drop_suspended_inside: bool,
        drop_suspended_after: bool,
        drop_restored_bytes: String,
        child_suspended: bool,
        child_restored_after_unmount: bool,
        child_restored_bytes: String,
        simultaneous_errs: Vec<String>,
        callback_nested_errs: Vec<String>,
        final_frame: String,
    }

    #[allow(non_snake_case)]
    fn Child() -> Element {
        let app = use_app();
        use_effect(move || {
            spawn(async move {
                let _held = app.suspend_terminal_manual().await.unwrap();
                std::future::pending::<()>().await;
            });
        });
        rsx! { text { "child" } }
    }

    fn scene(hooks: Hooks) -> Element {
        let app = use_app();
        let stdout = use_stdout();
        let stderr = use_stderr();
        let mut step = use_signal(|| 0u32);
        let show_child = use_signal(|| false);
        let mut keys = use_signal(String::new);
        hooks.app.set(Some(app));
        hooks.show_child.set(Some(show_child));
        hooks.step.set(Some(step));
        use_cursor(Some((2, 0)));
        use_paste(true, |_| {});
        let events = hooks.events.clone();
        let nested_errors = hooks.nested_errors.clone();
        let gate = hooks.gate.clone();
        use_input(true, move |key| match key.input() {
            "m" => {
                let events = events.clone();
                let nested_errors = nested_errors.clone();
                let gate = gate.clone();
                spawn(async move {
                    let handle = app.suspend_terminal_manual().await.unwrap();
                    events.borrow_mut().push("manual-entered".into());
                    nested_errors
                        .borrow_mut()
                        .push(app.suspend_terminal_manual().await.unwrap_err().to_string());
                    nested_errors
                        .borrow_mut()
                        .push(app.suspend_terminal(|| ()).await.unwrap_err().to_string());
                    nested_errors.borrow_mut().push(
                        app.suspend_terminal_async(|| async {})
                            .await
                            .unwrap_err()
                            .to_string(),
                    );
                    stdout.write("drop-manual-out\n");
                    stderr.write("drop-manual-err\n");
                    app.log("drop-manual-log");
                    step.set(1);
                    gate.wait().await;
                    let first = handle.resume();
                    let second = handle.resume();
                    second.await.unwrap();
                    events.borrow_mut().push("second-done".into());
                    first.await.unwrap();
                    events.borrow_mut().push("first-done".into());
                    handle.resume().await.unwrap();
                    events.borrow_mut().push("third-done".into());
                    stdout.write("post-manual\n");
                    step.set(2);
                });
            }
            ch => keys.write().push_str(ch),
        });
        rsx! {
            column {
                permanent { text { key: "h0", "hist0" } }
                text { "step={step} keys={keys}" }
                if show_child() {
                    Child {}
                }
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
            show_child: Rc::new(Cell::new(None)),
            step: Rc::new(Cell::new(None)),
            gate: Gate::default(),
            events: Rc::new(RefCell::new(Vec::new())),
            nested_errors: Rc::new(RefCell::new(Vec::new())),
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
        .with_kitty_keyboard(KittyKeyboardOptions::enabled());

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
        let _ = writer.take();

        renderer
            .input(Input::Key(Key::press(KeyCode::Char('m'))))
            .unwrap();
        let suspended_on_enter = renderer.is_suspended();
        let idle_on_enter = renderer.is_idle();
        let enter_bytes = writer.take();
        let raw_after_enter = raw_log.borrow().clone();
        let host_nested = renderer.suspend(|| ()).unwrap_err().to_string();

        queue.push("child");
        let consumed_while_suspended = renderer.read_input().unwrap();
        let child_bytes = queue.drain_all();
        renderer.render().unwrap();
        let mid_out = writer.take();
        let mid_err = err_writer.take();

        writer.hold_flush.set(true);
        hooks.gate.resolve();
        renderer.render().unwrap();
        let suspended_after_gate = renderer.is_suspended();
        let events_before_ack = hooks.events.borrow().clone();
        let repaint_bytes = writer.take();

        writer.hold_flush.set(false);
        renderer.wait_until_render_flush().unwrap();
        let after_ack = writer.take();
        let frame_after_ack = renderer.frame.plain();
        let raw_after_resume = raw_log.borrow().clone();
        let events = hooks.events.borrow().clone();
        let nested_errors = hooks.nested_errors.borrow().clone();

        let app = hooks.app.get().unwrap();
        let mut first_fut = app.suspend_terminal_manual();
        renderer.wait_until_render_flush().unwrap();
        let stale_handle = ready_ok(&mut first_fut);
        let mut r1 = stale_handle.resume();
        renderer.wait_until_render_flush().unwrap();
        ready_ok(&mut r1);
        let _ = writer.take();

        let mut second_fut = app.suspend_terminal_manual();
        renderer.wait_until_render_flush().unwrap();
        let active_handle = ready_ok(&mut second_fut);
        let _ = writer.take();
        let raw_count_during_second = raw_log.borrow().len();

        let mut stale_resume = stale_handle.resume();
        ready_ok(&mut stale_resume);
        renderer.render().unwrap();
        let stale_kept_suspended = renderer.is_suspended();
        let stale_bytes = writer.take();
        let stale_raw_delta = raw_log.borrow().len() - raw_count_during_second;

        let mut r2 = active_handle.resume();
        renderer.wait_until_render_flush().unwrap();
        ready_ok(&mut r2);
        let resumed_second = !renderer.is_suspended();

        let (drop_was_resumed, drop_suspended_inside) = {
            let mut fut = app.suspend_terminal_manual();
            renderer.wait_until_render_flush().unwrap();
            let handle = ready_ok(&mut fut);
            hooks.step.get().unwrap().set(3);
            let _ = writer.take();
            (handle.is_resumed(), renderer.is_suspended())
        };
        renderer.wait_until_render_flush().unwrap();
        let drop_suspended_after = renderer.is_suspended();
        let drop_restored_bytes = writer.take();

        hooks.show_child.get().unwrap().set(true);
        renderer.wait_until_render_flush().unwrap();
        let child_suspended = renderer.is_suspended();
        let _ = writer.take();

        hooks.show_child.get().unwrap().set(false);
        hooks.step.get().unwrap().set(4);
        renderer.wait_until_render_flush().unwrap();
        let child_restored_after_unmount = !renderer.is_suspended();
        let child_restored_bytes = writer.take();

        let mut sim1 = app.suspend_terminal_manual();
        let mut sim2 = app.suspend_terminal_manual();
        let mut sim3 = app.suspend_terminal(|| 7usize);
        renderer.wait_until_render_flush().unwrap();
        let sim_handle = ready_ok(&mut sim1);
        let simultaneous_errs = vec![ready_err(&mut sim2), ready_err(&mut sim3)];
        drop(sim_handle);
        renderer.wait_until_render_flush().unwrap();

        let cb_errs = Rc::new(RefCell::new(Vec::<String>::new()));
        let sync_rec = cb_errs.clone();
        let mut sync_fut = app.suspend_terminal(move || {
            let mut inner = app.suspend_terminal_manual();
            sync_rec.borrow_mut().push(ready_err(&mut inner));
        });
        renderer.wait_until_render_flush().unwrap();
        ready_ok(&mut sync_fut);

        let async_gate = Gate::default();
        let async_gate_inner = async_gate.clone();
        let async_rec = cb_errs.clone();
        let mut async_fut = app.suspend_terminal_async(move || async move {
            let err = app.suspend_terminal_manual().await.unwrap_err().to_string();
            async_rec.borrow_mut().push(err);
            async_gate_inner.wait().await;
        });
        renderer.wait_until_render_flush().unwrap();
        async_gate.resolve();
        renderer.wait_until_render_flush().unwrap();
        ready_ok(&mut async_fut);
        let callback_nested_errs = cb_errs.borrow().clone();

        renderer
            .input(Input::Key(Key::press(KeyCode::Char('z'))))
            .unwrap();
        renderer.render().unwrap();
        let final_frame = renderer.frame.plain();
        renderer.unmount().unwrap();

        Trace {
            suspended_on_enter,
            idle_on_enter,
            enter_bytes,
            raw_after_enter,
            nested_errors,
            host_nested,
            consumed_while_suspended,
            child_bytes,
            mid_out,
            mid_err,
            suspended_after_gate,
            events_before_ack,
            repaint_bytes,
            after_ack,
            frame_after_ack,
            raw_after_resume,
            events,
            stale_kept_suspended,
            stale_bytes,
            stale_raw_delta,
            resumed_second,
            drop_was_resumed,
            drop_suspended_inside,
            drop_suspended_after,
            drop_restored_bytes,
            child_suspended,
            child_restored_after_unmount,
            child_restored_bytes,
            simultaneous_errs,
            callback_nested_errs,
            final_frame,
        }
    }

    fn verify(
        Trace {
            suspended_on_enter,
            idle_on_enter,
            enter_bytes,
            raw_after_enter,
            nested_errors,
            host_nested,
            consumed_while_suspended,
            child_bytes,
            mid_out,
            mid_err,
            suspended_after_gate,
            events_before_ack,
            repaint_bytes,
            after_ack,
            frame_after_ack,
            raw_after_resume,
            events,
            stale_kept_suspended,
            stale_bytes,
            stale_raw_delta,
            resumed_second,
            drop_was_resumed,
            drop_suspended_inside,
            drop_suspended_after,
            drop_restored_bytes,
            child_suspended,
            child_restored_after_unmount,
            child_restored_bytes,
            simultaneous_errs,
            callback_nested_errs,
            final_frame,
        }: Trace,
    ) -> Result<(), String> {
        if !suspended_on_enter || idle_on_enter {
            return Err("expected suspended non-idle renderer".into());
        }
        if !has_all(
            &enter_bytes,
            &["\x1b[<u", "\x1b[?2004l", "\x1b[?1049l", "\x1b[?25h"],
        ) || raw_after_enter != [true, false]
        {
            return Err(format!(
                "bad manual enter: bytes={enter_bytes:?} raw={raw_after_enter:?}"
            ));
        }
        let triple_nested = [
            NESTED_SUSPEND_ERROR,
            NESTED_SUSPEND_ERROR,
            NESTED_SUSPEND_ERROR,
        ];
        if nested_errors != triple_nested || host_nested != NESTED_SUSPEND_ERROR {
            return Err(format!(
                "bad nested errors: inner={nested_errors:?} host={host_nested:?}"
            ));
        }
        if consumed_while_suspended || child_bytes != "child" {
            return Err("input leaked while manually suspended".into());
        }
        if !mid_out.is_empty() || !mid_err.is_empty() {
            return Err(format!(
                "output leaked while manually suspended: out={mid_out:?} err={mid_err:?}"
            ));
        }
        if suspended_after_gate || events_before_ack != ["manual-entered", "second-done"] {
            return Err(format!(
                "bad resume settlement before ack: suspended={suspended_after_gate} events={events_before_ack:?}"
            ));
        }
        if !has_all(
            &repaint_bytes,
            &["\x1b[?1049h", "hist0", "\x1b[>1u", "\x1b[?2004h", "step=1"],
        ) || repaint_bytes.contains("drop-manual")
        {
            return Err(format!("bad repaint before ack: {repaint_bytes:?}"));
        }
        if !after_ack.contains("post-manual") || frame_after_ack != "step=2 keys=" {
            return Err(format!(
                "missing post-resume continuation: bytes={after_ack:?} frame={frame_after_ack:?}"
            ));
        }
        if raw_after_resume != [true, false, true] {
            return Err(format!("unexpected raw transitions: {raw_after_resume:?}"));
        }
        if events != ["manual-entered", "second-done", "first-done", "third-done"] {
            return Err(format!("unexpected event order: {events:?}"));
        }
        if !stale_kept_suspended || !stale_bytes.is_empty() || stale_raw_delta != 0 {
            return Err("stale handle resume interfered with active suspension".into());
        }
        if !resumed_second {
            return Err("second manual handle did not resume".into());
        }
        if drop_was_resumed
            || !drop_suspended_inside
            || drop_suspended_after
            || !has_all(&drop_restored_bytes, &["\x1b[>1u", "\x1b[?2004h", "step=3"])
        {
            return Err(format!("bad scope drop restore: {drop_restored_bytes:?}"));
        }
        if !child_suspended
            || !child_restored_after_unmount
            || !has_all(
                &child_restored_bytes,
                &["\x1b[>1u", "\x1b[?2004h", "step=4"],
            )
        {
            return Err(format!(
                "bad child unmount restore: {child_restored_bytes:?}"
            ));
        }
        let pair_nested = [NESTED_SUSPEND_ERROR, NESTED_SUSPEND_ERROR];
        if simultaneous_errs != pair_nested || callback_nested_errs != pair_nested {
            return Err(format!(
                "bad simultaneous/callback nesting: sim={simultaneous_errs:?} cb={callback_nested_errs:?}"
            ));
        }
        if final_frame != "step=4 keys=z" {
            return Err(format!("unexpected final frame: {final_frame:?}"));
        }
        Ok(())
    }

    verify(capture())
}

#[test]
fn manual_handles_pipe_detached_and_unmount() {
    let raw_log = Rc::new(RefCell::new(Vec::<bool>::new()));
    let (mut renderer, _, app) = mount_simple_session(false, raw_log.clone());
    let mut f1 = app.suspend_terminal_manual();
    let mut f2 = app.suspend_terminal_manual();
    renderer.wait_until_render_flush().unwrap();
    let s1 = match poll_now(&mut f1) {
        Poll::Ready(Ok(s)) => s,
        _ => panic!("expected first non-interactive handle"),
    };
    let s2 = match poll_now(&mut f2) {
        Poll::Ready(Ok(s)) => s,
        _ => panic!("expected second non-interactive handle"),
    };
    assert_eq!(*raw_log.borrow(), [true]);
    let mut r1 = s1.resume();
    assert!(matches!(poll_now(&mut r1), Poll::Ready(Ok(()))));
    drop(s2);
    renderer.unmount().unwrap();
    assert_eq!(*raw_log.borrow(), [true, false]);

    let mut detached = app.suspend_terminal_manual();
    let handle = match poll_now(&mut detached) {
        Poll::Ready(Ok(s)) => s,
        _ => panic!("expected detached handle"),
    };
    let mut r = handle.resume();
    assert!(matches!(poll_now(&mut r), Poll::Ready(Ok(()))));

    let raw_log2 = Rc::new(RefCell::new(Vec::<bool>::new()));
    let (mut renderer2, writer2, app2) = mount_simple_session(true, raw_log2.clone());
    let mut f = app2.suspend_terminal_manual();
    renderer2.wait_until_render_flush().unwrap();
    let held = match poll_now(&mut f) {
        Poll::Ready(Ok(s)) => s,
        _ => panic!("expected interactive handle"),
    };
    assert!(renderer2.is_suspended());
    assert_eq!(*raw_log2.borrow(), [true, false]);
    renderer2.unmount().unwrap();
    let _ = writer2.take();
    let raw_after_unmount = raw_log2.borrow().clone();

    let mut late_resume = held.resume();
    assert!(matches!(poll_now(&mut late_resume), Poll::Ready(Ok(()))));
    assert!(writer2.take().is_empty());
    assert_eq!(*raw_log2.borrow(), raw_after_unmount);
}
