use super::{ExitResult, Renderer, writers};
use dioxus_core::prelude::*;
use std::io::{self, Write};

#[cfg(unix)]
mod unix_signals {
    use std::{
        ffi::c_int,
        sync::{
            Mutex,
            atomic::{AtomicI32, Ordering},
        },
    };

    const SIGHUP: c_int = 1;
    const SIGINT: c_int = 2;
    const SIGQUIT: c_int = 3;
    const SIGTERM: c_int = 15;
    const SIGNALS: [c_int; 4] = [SIGHUP, SIGINT, SIGQUIT, SIGTERM];

    const SIG_IGN: usize = 1;
    const SIG_ERR: usize = usize::MAX;

    unsafe extern "C" {
        fn signal(sig: c_int, handler: usize) -> usize;
        fn raise(sig: c_int) -> c_int;
    }

    static PENDING: AtomicI32 = AtomicI32::new(0);

    struct State {
        refs: usize,
        previous: [(c_int, usize); 4],
    }

    static STATE: Mutex<State> = Mutex::new(State {
        refs: 0,
        previous: [(0, SIG_ERR); 4],
    });

    extern "C" fn record_signal(sig: c_int) {
        let _ = PENDING.compare_exchange(0, sig, Ordering::SeqCst, Ordering::SeqCst);
    }

    // [spec:dtui:req:ink.host.cleanup]
    pub(crate) struct SignalGuard {
        _private: (),
    }

    impl SignalGuard {
        pub(crate) fn install() -> Self {
            let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
            if state.refs == 0 {
                PENDING.store(0, Ordering::SeqCst);
                let handler = record_signal as *const () as usize;
                for (slot, &sig) in state.previous.iter_mut().zip(SIGNALS.iter()) {
                    let prev = unsafe { signal(sig, handler) };
                    if prev == SIG_IGN {
                        // Preserve signals explicitly ignored by the parent environment.
                        unsafe { signal(sig, SIG_IGN) };
                        *slot = (sig, SIG_ERR);
                    } else {
                        *slot = (sig, prev);
                    }
                }
            }
            state.refs += 1;
            Self { _private: () }
        }

        pub(crate) fn pending(&self) -> Option<i32> {
            let sig = PENDING.load(Ordering::SeqCst);
            (sig != 0).then_some(sig)
        }

        pub(crate) fn take(&self) -> Option<i32> {
            let sig = PENDING.swap(0, Ordering::SeqCst);
            (sig != 0).then_some(sig)
        }
    }

    impl Drop for SignalGuard {
        fn drop(&mut self) {
            let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
            state.refs = state.refs.saturating_sub(1);
            if state.refs == 0 {
                for &(sig, prev) in &state.previous {
                    if prev != SIG_ERR {
                        unsafe { signal(sig, prev) };
                    }
                }
                state.previous = [(0, SIG_ERR); 4];
                PENDING.store(0, Ordering::SeqCst);
            }
        }
    }

    pub(crate) fn reraise(sig: i32) {
        unsafe {
            raise(sig as c_int);
        }
    }
}

#[cfg(not(unix))]
mod unix_signals {
    pub(crate) struct SignalGuard;

    impl SignalGuard {
        pub(crate) fn install() -> Self {
            Self
        }

        pub(crate) fn pending(&self) -> Option<i32> {
            None
        }

        pub(crate) fn take(&self) -> Option<i32> {
            None
        }
    }

    pub(crate) fn reraise(_sig: i32) {}
}

pub(super) use unix_signals::{SignalGuard, reraise};

impl<W: Write> Renderer<W> {
    // [spec:dtui:req:ink.host.cleanup]
    pub(super) fn start_teardown(&mut self) {
        if self.exit.is_started() {
            return;
        }
        let logs = self.app.requests.peek().logs.clone();
        let mounted = self.app.concurrent.peek().is_mounted();
        self.flush.begin_unmount();
        self.output.begin_unmount();
        if mounted
            && !self.is_suspended()
            && (self.output.options.debug
                || self.frames.pending
                || !logs.borrow().is_empty()
                || self.output.needs_unmount_render()
                || (!self.output.options.concurrent && self.has_dirty_dom()))
        {
            // A failed final render must not prevent mode restoration or listener cleanup.
            let _ = self.render();
        } else if !self.is_suspended() && !logs.borrow().is_empty() {
            let _ = writers::Delivery::Live.send(&mut self.output, &mut self.stderr, logs.take());
        }
        if self.exit.is_started() {
            return;
        }
        let outcome = {
            let mut requests = self.app.requests.write();
            requests.exit_locked = true;
            requests.exit.take().unwrap_or(ExitResult::Empty)
        };
        self.teardown_with_outcome(outcome);
    }

    // [spec:dtui:req:ink.host.cleanup]
    pub(super) fn teardown_with_outcome(&mut self, outcome: ExitResult) {
        if self.exit.is_started() {
            return;
        }
        self.flush.begin_unmount();
        let logs = self.app.requests.peek().logs.clone();
        {
            let mut requests = self.app.requests.write();
            requests.exit_locked = true;
            requests.exit = None;
        }
        self.exit.begin_flushing(outcome);
        self.input_decoder.reset();
        self.console.restore();
        // Keep the alternate buffer active while component destructors use the streams.
        drop(std::mem::replace(
            &mut self.dom,
            VirtualDom::new(|| VNode::empty()),
        ));
        self.suspend.close();
        let _ = writers::Delivery::Cleanup.send(&mut self.output, &mut self.stderr, logs.take());
        self.stderr = Box::new(io::sink());
        let _ = self.stdin.shutdown();
        self.registration.take();
        self.output.on_render = None;
        self.output.prepare_shutdown();
    }
}

// [spec:dtui:req:ink.host.cleanup]
impl<W: Write> Drop for Renderer<W> {
    fn drop(&mut self) {
        if self.exit.is_settled() {
            return;
        }
        if !self.exit.is_started() {
            let outcome = self
                .app
                .requests
                .try_write()
                .ok()
                .map(|mut requests| {
                    requests.exit_locked = true;
                    requests.exit.take().unwrap_or(ExitResult::Empty)
                })
                .unwrap_or(ExitResult::Empty);
            self.teardown_with_outcome(outcome);
        }
        let _ = self.complete_shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use std::{
        cell::{Cell, RefCell},
        io::Read,
        pin::Pin,
        rc::Rc,
        task::{Context, Poll, Waker},
        time::Duration,
    };

    #[derive(Clone, Default)]
    struct ScriptedWriter {
        events: Rc<RefCell<Vec<String>>>,
        bytes: Rc<RefCell<Vec<u8>>>,
        fail_all: Rc<Cell<bool>>,
        fail_on: Rc<RefCell<Option<String>>>,
        write_calls: Rc<Cell<usize>>,
        flush_calls: Rc<Cell<usize>>,
    }

    impl Write for ScriptedWriter {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.write_calls.set(self.write_calls.get() + 1);
            let text = String::from_utf8_lossy(data).into_owned();
            if self.fail_all.get() {
                self.events.borrow_mut().push(format!("fail:{text}"));
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed"));
            }
            let should_fail = self
                .fail_on
                .borrow()
                .as_deref()
                .is_some_and(|pattern| text.contains(pattern));
            if should_fail {
                self.fail_on.borrow_mut().take();
                self.events.borrow_mut().push(format!("fail-once:{text}"));
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "fault"));
            }
            self.bytes.borrow_mut().extend_from_slice(data);
            self.events.borrow_mut().push(format!("ok:{text}"));
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            self.flush_calls.set(self.flush_calls.get() + 1);
            if self.fail_all.get() {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed"));
            }
            Ok(())
        }
    }

    struct TrackedReader {
        dropped: Rc<Cell<bool>>,
    }

    impl Read for TrackedReader {
        fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
            Ok(0)
        }
    }

    impl Drop for TrackedReader {
        fn drop(&mut self) {
            self.dropped.set(true);
        }
    }

    struct TrackedStderr {
        bytes: Rc<RefCell<Vec<u8>>>,
        dropped: Rc<Cell<bool>>,
    }

    impl Write for TrackedStderr {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.bytes.borrow_mut().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Drop for TrackedStderr {
        fn drop(&mut self) {
            self.dropped.set(true);
        }
    }

    #[derive(Clone, PartialEq)]
    struct FullProps {
        events: Rc<RefCell<Vec<String>>>,
        exit_mode: u8,
    }

    #[component]
    fn FullApp(props: FullProps) -> Element {
        let app = use_app();
        let stdin = use_stdin();
        let events = props.events.clone();
        let exit_mode = props.exit_mode;
        use_hook(|| {
            let _ = stdin.set_raw_mode(true);
        });
        use_stdin_data({
            let events = events.clone();
            move |bytes| {
                events
                    .borrow_mut()
                    .push(format!("data:{}", String::from_utf8_lossy(bytes)));
            }
        });
        use_input(true, move |_| match exit_mode {
            1 => app.exit(Ok(7)),
            2 => app.exit_error(io::Error::other("app-failed")),
            _ => app.exit_empty(),
        });
        use_paste(true, |_| {});
        use_drop(move || {
            events.borrow_mut().push("component:drop".into());
            app.log("bye-out");
            app.log_error("bye-err");
        });
        rsx! { text { "ready" } }
    }

    // [spec:dtui:req:ink.host.cleanup/test]
    #[test]
    fn teardown_restores_modes_across_failures() -> Result<(), String> {
        #[derive(Clone, Copy)]
        enum Fault {
            None,
            FailOncePaste,
            FailOnceKitty,
            FailAllStdout,
            FailRawDisable,
            DropWithoutUnmount,
        }

        struct Outcome {
            fault: Fault,
            exit_mode: u8,
            result: String,
            waiter: String,
            raw_disables: usize,
            stdin_dropped: bool,
            stderr_dropped: bool,
            stderr_text: String,
            cleanup_before_alt: bool,
            attempted_paste: bool,
            attempted_kitty: bool,
            attempted_alt: bool,
            attempted_cursor: bool,
            repeat_writes: usize,
            repeat_raw_disables: usize,
        }

        fn run(fault: Fault, exit_mode: u8) -> Outcome {
            let events = Rc::new(RefCell::new(Vec::new()));
            let writer = ScriptedWriter {
                events: events.clone(),
                ..ScriptedWriter::default()
            };
            let stdin_dropped = Rc::new(Cell::new(false));
            let stderr_dropped = Rc::new(Cell::new(false));
            let stderr_bytes = Rc::new(RefCell::new(Vec::new()));
            let raw_disables = Rc::new(Cell::new(0usize));
            let raw_events = events.clone();
            let raw_count = raw_disables.clone();
            let fail_raw = matches!(fault, Fault::FailRawDisable);
            let stdin = InputStream::with_raw_mode(
                TrackedReader {
                    dropped: stdin_dropped.clone(),
                },
                move |enabled| {
                    raw_events.borrow_mut().push(format!("raw:{enabled}"));
                    if !enabled {
                        raw_count.set(raw_count.get() + 1);
                        if fail_raw {
                            return Err(io::Error::other("raw-disable-failed"));
                        }
                    }
                    Ok(())
                },
            );
            let stderr = TrackedStderr {
                bytes: stderr_bytes.clone(),
                dropped: stderr_dropped.clone(),
            };
            let options = Options {
                columns: 20,
                rows: 5,
                interactive: true,
                stdout_is_tty: true,
                alternate_screen: true,
                screen_reader: false,
                ..Options::default()
            }
            .with_kitty_keyboard(KittyKeyboardOptions::enabled());
            let mut renderer = Renderer::mount_with_streams(
                VirtualDom::new_with_props(
                    FullApp,
                    FullProps {
                        events: events.clone(),
                        exit_mode,
                    },
                ),
                writer.clone(),
                stdin,
                stderr,
                options,
            )
            .unwrap();
            let mut waiter = renderer.exit_waiter();
            renderer
                .input(Input::Key(Key::press(KeyCode::Char('x'))))
                .unwrap();

            events.borrow_mut().clear();
            match fault {
                Fault::None | Fault::FailRawDisable | Fault::DropWithoutUnmount => {}
                Fault::FailOncePaste => {
                    *writer.fail_on.borrow_mut() = Some("\x1b[?2004l".into());
                }
                Fault::FailOnceKitty => {
                    *writer.fail_on.borrow_mut() = Some("\x1b[<u".into());
                }
                Fault::FailAllStdout => {
                    writer.fail_all.set(true);
                }
            }

            let (result, repeat_writes, repeat_raw_disables) = match fault {
                Fault::DropWithoutUnmount => {
                    drop(renderer);
                    ("dropped".into(), 0, 0)
                }
                _ => {
                    renderer.begin_unmount().unwrap();
                    let writes_after = writer.write_calls.get();
                    let raw_after = raw_disables.get();
                    renderer.begin_unmount().unwrap();
                    let _ = renderer.wait_until_exit().unwrap();
                    let res = match renderer.unmount() {
                        Ok(code) => format!("ok:{code}"),
                        Err(err) => format!("err:{err}"),
                    };
                    (
                        res,
                        writer.write_calls.get() - writes_after,
                        raw_disables.get() - raw_after,
                    )
                }
            };

            let waiter_str =
                match Pin::new(&mut waiter).poll(&mut Context::from_waker(Waker::noop())) {
                    Poll::Ready(ExitResult::Empty) => "empty".into(),
                    Poll::Ready(ExitResult::Value(v)) => {
                        format!("ok:{}", v.downcast_ref::<i32>().copied().unwrap_or(-1))
                    }
                    Poll::Ready(ExitResult::Error(e)) => format!("err:{e}"),
                    Poll::Pending => "pending".into(),
                };

            let ev = events.borrow();
            let drop_pos = ev.iter().position(|e| e == "component:drop");
            let alt_pos = ev.iter().position(|e| e.contains("\x1b[?1049l"));
            let attempted_paste = ev.iter().any(|e| e.contains("\x1b[?2004l"));
            let attempted_kitty = ev.iter().any(|e| e.contains("\x1b[<u"));
            let attempted_alt = alt_pos.is_some();
            let attempted_cursor = ev.iter().any(|e| e.contains("\x1b[?25h"));
            Outcome {
                fault,
                exit_mode,
                result,
                waiter: waiter_str,
                raw_disables: raw_disables.get(),
                stdin_dropped: stdin_dropped.get(),
                stderr_dropped: stderr_dropped.get(),
                stderr_text: String::from_utf8_lossy(&stderr_bytes.borrow()).into_owned(),
                cleanup_before_alt: matches!((drop_pos, alt_pos), (Some(d), Some(a)) if d < a),
                attempted_paste,
                attempted_kitty,
                attempted_alt,
                attempted_cursor,
                repeat_writes,
                repeat_raw_disables,
            }
        }

        fn check(
            Outcome {
                fault,
                exit_mode,
                result,
                waiter,
                raw_disables,
                stdin_dropped,
                stderr_dropped,
                stderr_text,
                cleanup_before_alt,
                attempted_paste,
                attempted_kitty,
                attempted_alt,
                attempted_cursor,
                repeat_writes,
                repeat_raw_disables,
            }: Outcome,
        ) -> Result<(), String> {
            let expected = match exit_mode {
                1 => "ok:7",
                2 => "err:app-failed",
                _ => "ok:0",
            };
            let expected_waiter = match exit_mode {
                1 => "ok:7",
                2 => "err:app-failed",
                _ => "empty",
            };
            if !matches!(fault, Fault::DropWithoutUnmount) && result != expected {
                return Err(format!("expected result {expected}, got {result}"));
            }
            if waiter != expected_waiter {
                return Err(format!("expected waiter {expected_waiter}, got {waiter}"));
            }
            if raw_disables != 1
                || !stdin_dropped
                || !stderr_dropped
                || !stderr_text.contains("bye-err")
                || !cleanup_before_alt
                || !attempted_paste
                || !attempted_kitty
                || !attempted_alt
                || !attempted_cursor
                || repeat_writes != 0
                || repeat_raw_disables != 0
            {
                return Err(format!(
                    "incomplete cleanup: raw={raw_disables} stdin={stdin_dropped} stderr={stderr_dropped} err={stderr_text:?} order={cleanup_before_alt} modes=({attempted_paste},{attempted_kitty},{attempted_alt},{attempted_cursor}) dup=({repeat_writes},{repeat_raw_disables})",
                ));
            }
            Ok(())
        }

        for fault in [
            Fault::None,
            Fault::FailOncePaste,
            Fault::FailOnceKitty,
            Fault::FailAllStdout,
            Fault::FailRawDisable,
            Fault::DropWithoutUnmount,
        ] {
            for exit_mode in [0, 1, 2] {
                check(run(fault, exit_mode))?;
            }
        }
        Ok(())
    }

    #[test]
    fn pending_kitty_probe_cancels_even_when_writer_fails() {
        let writer = ScriptedWriter::default();
        let options = Options {
            interactive: true,
            stdout_is_tty: true,
            screen_reader: false,
            ..Options::default()
        }
        .with_kitty_keyboard(KittyKeyboardOptions::default());
        let mut renderer = Renderer::mount_with_streams(
            VirtualDom::new(|| rsx! { text { "probe" } }),
            writer.clone(),
            InputStream::tty(io::empty()),
            io::sink(),
            options,
        )
        .unwrap();
        assert_eq!(
            renderer.next_kitty_timeout(),
            Some(Duration::from_millis(200))
        );
        writer.fail_all.set(true);
        renderer.begin_unmount().unwrap();
        assert_eq!(renderer.next_kitty_timeout(), None);
        assert!(renderer.wait_until_exit().unwrap().is_empty());
        assert_eq!(renderer.unmount().unwrap(), 0);
    }

    #[test]
    fn signal_guard_installs_and_restores_cleanly() {
        let first = SignalGuard::install();
        assert_eq!(first.pending(), None);
        let second = SignalGuard::install();
        assert_eq!(second.take(), None);
        drop(second);
        assert_eq!(first.pending(), None);
        drop(first);
    }
}
