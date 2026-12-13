use super::{tests::Gate, *};
use crate::{
    prelude::*,
    runtime::{ConsoleStream, console_log, with_console_sink},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    task::{Context, Poll, Waker},
};

#[derive(Clone, Default)]
struct FaultWriter {
    bytes: Rc<RefCell<Vec<u8>>>,
    events: Rc<RefCell<Vec<String>>>,
    fail_all: Rc<Cell<bool>>,
    fail_next: Rc<Cell<bool>>,
    fail_on: Rc<RefCell<Option<String>>>,
}

impl FaultWriter {
    fn take(&self) -> String {
        String::from_utf8(std::mem::take(&mut *self.bytes.borrow_mut())).unwrap()
    }

    fn take_events(&self) -> Vec<String> {
        std::mem::take(&mut *self.events.borrow_mut())
    }
}

impl Write for FaultWriter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let text = String::from_utf8_lossy(data).into_owned();
        if self.fail_all.get() {
            self.events.borrow_mut().push(format!("fail:{text}"));
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed-stdout"));
        }
        if self.fail_next.replace(false) {
            self.events.borrow_mut().push(format!("fail-next:{text}"));
            return Err(io::Error::other("write-fault-next"));
        }
        let matched = self
            .fail_on
            .borrow()
            .as_deref()
            .is_some_and(|needle| text.contains(needle));
        if matched {
            self.fail_on.borrow_mut().take();
            self.events.borrow_mut().push(format!("fail-on:{text}"));
            return Err(io::Error::other("write-fault-match"));
        }
        self.bytes.borrow_mut().extend_from_slice(data);
        self.events.borrow_mut().push(format!("ok:{text}"));
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.fail_all.get() {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed-stdout"));
        }
        Ok(())
    }
}

#[derive(Clone, Default)]
struct RawController {
    transitions: Rc<RefCell<Vec<String>>>,
    is_raw: Rc<Cell<bool>>,
    fail_disable_once: Rc<Cell<bool>>,
    fail_enable_once: Rc<Cell<bool>>,
}

impl RawController {
    fn stream(&self) -> InputStream {
        let transitions = self.transitions.clone();
        let is_raw = self.is_raw.clone();
        let fail_disable = self.fail_disable_once.clone();
        let fail_enable = self.fail_enable_once.clone();
        InputStream::with_raw_mode(io::empty(), move |on| {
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

#[derive(Clone)]
struct Harness {
    app: Rc<Cell<Option<App>>>,
    step: Rc<Cell<Option<Signal<u32>>>>,
}

impl PartialEq for Harness {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

fn recovery_scene(harness: Harness) -> Element {
    let app = use_app();
    let step = use_signal(|| 0u32);
    harness.app.set(Some(app));
    harness.step.set(Some(step));
    use_cursor(Some((2, 0)));
    use_input(true, |_| {});
    use_paste(true, |_| {});
    rsx! {
        column {
            permanent { text { key: "h0", "hist0" } }
            text { "step={step}" }
        }
    }
}

struct Session {
    renderer: Renderer<FaultWriter>,
    writer: FaultWriter,
    raw: RawController,
    app: App,
    step: Signal<u32>,
}

fn mount_full(alternate_screen: bool) -> Session {
    let writer = FaultWriter::default();
    let raw = RawController::default();
    let harness = Harness {
        app: Rc::new(Cell::new(None)),
        step: Rc::new(Cell::new(None)),
    };
    let options = Options {
        columns: 30,
        rows: 10,
        interactive: true,
        stdout_is_tty: true,
        alternate_screen,
        screen_reader: false,
        patch_console: true,
        ..Options::default()
    }
    .with_kitty_keyboard(KittyKeyboardOptions::enabled());
    let renderer = Renderer::mount_with_streams(
        VirtualDom::new_with_props(recovery_scene, harness.clone()),
        writer.clone(),
        raw.stream(),
        io::sink(),
        options,
    )
    .unwrap();
    Session {
        renderer,
        writer,
        raw,
        app: harness.app.take().unwrap(),
        step: harness.step.take().unwrap(),
    }
}

fn poll_now<F: Future + Unpin>(future: &mut F) -> Poll<F::Output> {
    Pin::new(future).poll(&mut Context::from_waker(Waker::noop()))
}

fn has_all(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().all(|needle| haystack.contains(needle))
}

#[derive(Clone, Copy)]
enum Fault {
    HostErr,
    HostPanic,
    SyncErr,
    SyncPanic,
    AsyncFactoryPanic,
    AsyncErr,
    AsyncPanic,
    BeginEraseWrite,
    BeginPasteWrite,
    BeginKittyWrite,
    BeginAltWrite,
    BeginRawPause,
    ResumeRawEnable,
    ResumeAltWrite,
    ResumeCursorWrite,
    ResumeHistoryWrite,
    ResumeKittyWrite,
    ResumePasteWrite,
    ResumeDrawWrite,
    ResumeClosedStdout,
    DropResumeRawEnable,
}

impl Fault {
    fn expected_error(self) -> &'static str {
        match self {
            Self::HostErr => "host-err",
            Self::HostPanic => "host-panic",
            Self::SyncErr => "sync-err",
            Self::SyncPanic => "true:sync-panic",
            Self::AsyncFactoryPanic => "true:factory-panic",
            Self::AsyncErr => "async-err",
            Self::AsyncPanic => "true:async-panic",
            Self::BeginEraseWrite => "write-fault-next",
            Self::BeginPasteWrite | Self::BeginKittyWrite | Self::BeginAltWrite => {
                "write-fault-match"
            }
            Self::BeginRawPause => "pause-raw-failed",
            Self::ResumeRawEnable => "resume-raw-failed",
            Self::ResumeAltWrite
            | Self::ResumeCursorWrite
            | Self::ResumeHistoryWrite
            | Self::ResumeKittyWrite
            | Self::ResumePasteWrite
            | Self::ResumeDrawWrite => "write-fault-match",
            Self::ResumeClosedStdout => "cb-unmasked",
            Self::DropResumeRawEnable => "dropped",
        }
    }

    fn is_resume_fault(self) -> bool {
        matches!(
            self,
            Self::ResumeRawEnable
                | Self::ResumeAltWrite
                | Self::ResumeCursorWrite
                | Self::ResumeHistoryWrite
                | Self::ResumeKittyWrite
                | Self::ResumePasteWrite
                | Self::ResumeDrawWrite
                | Self::ResumeClosedStdout
                | Self::DropResumeRawEnable
        )
    }

    fn resume_write_needle(self) -> Option<&'static str> {
        match self {
            Self::ResumeAltWrite => Some("\x1b[?1049h"),
            Self::ResumeCursorWrite => Some("\x1b[?25l"),
            Self::ResumeHistoryWrite => Some("hist0"),
            Self::ResumeKittyWrite => Some("\x1b[>1u"),
            Self::ResumePasteWrite => Some("\x1b[?2004h"),
            Self::ResumeDrawWrite => Some("step=1"),
            _ => None,
        }
    }

    fn begin_write_needle(self) -> Option<&'static str> {
        match self {
            Self::BeginPasteWrite => Some("\x1b[?2004l"),
            Self::BeginKittyWrite => Some("\x1b[<u"),
            Self::BeginAltWrite => Some("\x1b[?1049l"),
            _ => None,
        }
    }
}

struct Outcome {
    fault: Fault,
    reported: String,
    suspended_after: bool,
    raw_after_fault: bool,
    console_works: bool,
    next_draw_ok: bool,
    followup_ok: bool,
    final_raw: bool,
    attempted_steps: Vec<String>,
    followup_bytes: String,
}

fn unwrap_future_err<T: Unpin + std::fmt::Debug>(fut: &mut SuspendFuture<T>) -> String {
    match poll_now(fut) {
        Poll::Ready(Err(err)) => err.to_string(),
        other => format!("unexpected:{other:?}"),
    }
}

fn trigger_callback_fault(session: &mut Session, fault: Fault) -> String {
    let mut step = session.step;
    match fault {
        Fault::HostErr => session
            .renderer
            .suspend(|| {
                console_log("suppressed");
                step.set(1);
                Err::<(), &'static str>("host-err")
            })
            .unwrap()
            .unwrap_err()
            .to_owned(),
        Fault::HostPanic => {
            let unwound = catch_unwind(AssertUnwindSafe(|| {
                let _ = session.renderer.suspend(|| {
                    console_log("suppressed");
                    step.set(1);
                    panic!("host-panic");
                });
            }));
            if unwound.is_err() {
                "host-panic".into()
            } else {
                "no-panic".into()
            }
        }
        Fault::SyncErr => {
            let mut fut = session.app.suspend_terminal(move || {
                console_log("suppressed");
                step.set(1);
                Err::<(), &'static str>("sync-err")
            });
            session.renderer.wait_until_render_flush().unwrap();
            match poll_now(&mut fut) {
                Poll::Ready(Ok(Err(err))) => err.into(),
                other => format!("unexpected:{other:?}"),
            }
        }
        Fault::SyncPanic => {
            let mut fut = session.app.suspend_terminal(move || {
                console_log("suppressed");
                step.set(1);
                panic!("sync-panic");
            });
            let unwound = catch_unwind(AssertUnwindSafe(|| {
                let _ = session.renderer.wait_until_render_flush();
            }));
            format!("{}:{}", unwound.is_err(), unwrap_future_err(&mut fut))
        }
        Fault::AsyncFactoryPanic => {
            let mut fut = session
                .app
                .suspend_terminal_async(move || -> std::future::Ready<()> {
                    console_log("suppressed");
                    panic!("factory-panic");
                });
            let unwound = catch_unwind(AssertUnwindSafe(|| {
                let _ = session.renderer.wait_until_render_flush();
            }));
            format!("{}:{}", unwound.is_err(), unwrap_future_err(&mut fut))
        }
        Fault::AsyncErr => {
            let gate = Gate::default();
            let inner = gate.clone();
            let mut fut = session.app.suspend_terminal_async(move || async move {
                console_log("suppressed");
                step.set(1);
                inner.wait().await;
                Err::<(), &'static str>("async-err")
            });
            session.renderer.wait_until_render_flush().unwrap();
            gate.resolve();
            session.renderer.wait_until_render_flush().unwrap();
            match poll_now(&mut fut) {
                Poll::Ready(Ok(Err(err))) => err.into(),
                other => format!("unexpected:{other:?}"),
            }
        }
        Fault::AsyncPanic => {
            let gate = Gate::default();
            let inner = gate.clone();
            let mut fut = session.app.suspend_terminal_async(move || async move {
                console_log("suppressed");
                step.set(1);
                inner.wait().await;
                panic!("async-panic");
            });
            session.renderer.wait_until_render_flush().unwrap();
            gate.resolve();
            let unwound = catch_unwind(AssertUnwindSafe(|| {
                let _ = session.renderer.wait_until_render_flush();
            }));
            format!("{}:{}", unwound.is_err(), unwrap_future_err(&mut fut))
        }
        _ => unreachable!(),
    }
}

fn trigger_handoff_fault(session: &mut Session, fault: Fault) -> String {
    let mut step = session.step;
    if let Some(needle) = fault.begin_write_needle() {
        *session.writer.fail_on.borrow_mut() = Some(needle.into());
        let mut fut = session.app.suspend_terminal(|| 1usize);
        session.renderer.wait_until_render_flush().unwrap();
        return unwrap_future_err(&mut fut);
    }
    if let Some(needle) = fault.resume_write_needle() {
        let writer = session.writer.clone();
        return session
            .renderer
            .suspend(move || {
                let _ = writer.take_events();
                *writer.fail_on.borrow_mut() = Some(needle.into());
                step.set(1);
                42usize
            })
            .unwrap_err()
            .to_string();
    }
    match fault {
        Fault::BeginEraseWrite => {
            session.writer.fail_next.set(true);
            let mut fut = session.app.suspend_terminal(|| 1usize);
            session.renderer.wait_until_render_flush().unwrap();
            unwrap_future_err(&mut fut)
        }
        Fault::BeginRawPause => {
            session.raw.fail_disable_once.set(true);
            let mut fut = session.app.suspend_terminal(|| 1usize);
            session.renderer.wait_until_render_flush().unwrap();
            unwrap_future_err(&mut fut)
        }
        Fault::ResumeRawEnable => {
            let mut mf = session.app.suspend_terminal_manual();
            session.renderer.wait_until_render_flush().unwrap();
            let Poll::Ready(Ok(handle)) = poll_now(&mut mf) else {
                panic!("expected manual handle");
            };
            let _ = session.writer.take_events();
            session.raw.fail_enable_once.set(true);
            step.set(1);
            let mut rf = handle.resume();
            session.renderer.wait_until_render_flush().unwrap();
            unwrap_future_err(&mut rf)
        }
        Fault::ResumeClosedStdout => {
            let writer = session.writer.clone();
            let mut fut = session.app.suspend_terminal(move || {
                let _ = writer.take_events();
                writer.fail_all.set(true);
                step.set(1);
                Err::<(), &'static str>("cb-unmasked")
            });
            let _ = session.renderer.render();
            session.writer.fail_all.set(false);
            match poll_now(&mut fut) {
                Poll::Ready(Ok(Err(err))) => err.into(),
                other => format!("unexpected:{other:?}"),
            }
        }
        Fault::DropResumeRawEnable => {
            {
                let mut mf = session.app.suspend_terminal_manual();
                session.renderer.wait_until_render_flush().unwrap();
                let Poll::Ready(Ok(_handle)) = poll_now(&mut mf) else {
                    panic!("expected manual handle");
                };
                let _ = session.writer.take_events();
                session.raw.fail_enable_once.set(true);
                step.set(1);
            }
            session.renderer.wait_until_render_flush().unwrap();
            "dropped".into()
        }
        _ => unreachable!(),
    }
}

fn run_fault(fault: Fault) -> Outcome {
    let prior = Rc::new(RefCell::new(Vec::<(ConsoleStream, String)>::new()));
    let sink = prior.clone();
    with_console_sink(
        move |stream, data| {
            sink.borrow_mut()
                .push((stream, String::from_utf8_lossy(data).into_owned()));
        },
        || {
            let mut session = mount_full(true);
            let _ = session.writer.take();
            let _ = session.writer.take_events();

            let reported = match fault {
                Fault::HostErr
                | Fault::HostPanic
                | Fault::SyncErr
                | Fault::SyncPanic
                | Fault::AsyncFactoryPanic
                | Fault::AsyncErr
                | Fault::AsyncPanic => trigger_callback_fault(&mut session, fault),
                _ => trigger_handoff_fault(&mut session, fault),
            };

            let attempted_steps = session.writer.take_events();
            let suspended_after = session.renderer.is_suspended();
            let raw_after_fault = session.raw.is_raw.get();

            let _ = session.writer.take();
            console_log("console-ok");
            session.step.set(2);
            let next_draw_ok = session.renderer.render().is_ok()
                && session.renderer.frame.plain().contains("step=2");
            let after_draw = session.writer.take();
            let console_works =
                after_draw.contains("console-ok") && !after_draw.contains("suppressed");

            let _ = session.writer.take();
            let mut step = session.step;
            let followup_ok = session
                .renderer
                .suspend(move || {
                    step.set(3);
                    99usize
                })
                .is_ok_and(|value| value == 99)
                && !session.renderer.is_suspended()
                && session.renderer.frame.plain().contains("step=3");
            let followup_bytes = session.writer.take();

            let raw = session.raw.clone();
            session.renderer.unmount().unwrap();
            let final_raw = raw.is_raw.get();

            Outcome {
                fault,
                reported,
                suspended_after,
                raw_after_fault,
                console_works,
                next_draw_ok,
                followup_ok,
                final_raw,
                attempted_steps,
                followup_bytes,
            }
        },
    )
}

// [spec:dtui:req:ink.runtime.recovery/test]
#[test]
fn failed_handoffs_and_unwinding_callbacks_recover_modes() -> Result<(), String> {
    fn capture(fault: Fault) -> Outcome {
        run_fault(fault)
    }

    fn check(
        Outcome {
            fault,
            reported,
            suspended_after,
            raw_after_fault,
            console_works,
            next_draw_ok,
            followup_ok,
            final_raw,
            attempted_steps,
            followup_bytes,
        }: Outcome,
    ) -> Result<(), String> {
        let expected = fault.expected_error();
        if reported != expected {
            return Err(format!("expected {expected:?}, got {reported:?}"));
        }
        if suspended_after || !console_works || !next_draw_ok || !followup_ok || final_raw {
            return Err(format!(
                "recovery incomplete: suspended={suspended_after} console={console_works} next_draw={next_draw_ok} followup={followup_ok} final_raw={final_raw}"
            ));
        }
        let expected_raw_after =
            !matches!(fault, Fault::ResumeRawEnable | Fault::DropResumeRawEnable);
        if raw_after_fault != expected_raw_after {
            return Err(format!(
                "unexpected raw_after_fault={raw_after_fault}, want {expected_raw_after}"
            ));
        }
        if fault.is_resume_fault() {
            let repaint_marker = if matches!(fault, Fault::ResumeClosedStdout) {
                "\x1b[?2026h"
            } else {
                "step=1"
            };
            let joined = attempted_steps.join("|");
            for needle in [
                "\x1b[?1049h",
                "\x1b[?25l",
                "hist0",
                "\x1b[>1u",
                "\x1b[?2004h",
                repaint_marker,
            ] {
                if !joined.contains(needle) {
                    return Err(format!(
                        "resume short-circuited before {needle:?}: events={attempted_steps:?}"
                    ));
                }
            }
        }
        if !has_all(
            &followup_bytes,
            &["\x1b[?1049h", "hist0", "\x1b[>1u", "\x1b[?2004h", "step=3"],
        ) {
            return Err(format!(
                "followup suspend did not restore modes: {followup_bytes:?}"
            ));
        }
        Ok(())
    }

    for fault in [
        Fault::HostErr,
        Fault::HostPanic,
        Fault::SyncErr,
        Fault::SyncPanic,
        Fault::AsyncFactoryPanic,
        Fault::AsyncErr,
        Fault::AsyncPanic,
        Fault::BeginEraseWrite,
        Fault::BeginPasteWrite,
        Fault::BeginKittyWrite,
        Fault::BeginAltWrite,
        Fault::BeginRawPause,
        Fault::ResumeRawEnable,
        Fault::ResumeAltWrite,
        Fault::ResumeCursorWrite,
        Fault::ResumeHistoryWrite,
        Fault::ResumeKittyWrite,
        Fault::ResumePasteWrite,
        Fault::ResumeDrawWrite,
        Fault::ResumeClosedStdout,
        Fault::DropResumeRawEnable,
    ] {
        check(capture(fault))?;
    }
    Ok(())
}

#[test]
fn failed_resume_recovers_paste_on_next_draw() {
    let mut session = mount_full(false);
    let _ = session.writer.take();

    let writer = session.writer.clone();
    let mut step = session.step;
    let err = session
        .renderer
        .suspend(move || {
            *writer.fail_on.borrow_mut() = Some("\x1b[?2004h".into());
            step.set(1);
        })
        .unwrap_err();
    assert_eq!(err.to_string(), "write-fault-match");
    assert!(!session.renderer.is_suspended());
    let resumed_out = session.writer.take();
    assert!(resumed_out.contains("step=1"));
    assert!(!resumed_out.contains("\x1b[?2004h"));

    session.step.set(2);
    session.renderer.render().unwrap();
    let next_out = session.writer.take();
    assert!(next_out.contains("\x1b[?2004h"));
    assert!(next_out.contains("step=2"));
    session.renderer.unmount().unwrap();
}

#[test]
fn cancelled_async_suspension_restores_modes_on_unmount() {
    let mut session = mount_full(true);
    let _ = session.writer.take();
    let mut fut = session
        .app
        .suspend_terminal_async(|| std::future::pending::<()>());
    session.renderer.wait_until_render_flush().unwrap();
    assert!(session.renderer.is_suspended());
    assert!(!session.raw.is_raw.get());
    let raw = session.raw.clone();
    session.renderer.unmount().unwrap();
    let outcome = poll_now(&mut fut);
    assert!(matches!(
        outcome,
        Poll::Ready(Err(err)) if err.kind() == io::ErrorKind::Interrupted
    ));
    assert!(!raw.is_raw.get());
}
