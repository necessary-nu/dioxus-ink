use dioxus_tui::prelude::*;
use std::{
    cell::{Cell, RefCell},
    io::{self, Write},
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

#[derive(Clone, Default)]
struct CleanupWriter {
    events: Rc<RefCell<Vec<String>>>,
    all_bytes: Rc<RefCell<Vec<u8>>>,
    teardown_bytes: Rc<RefCell<Vec<u8>>>,
    in_teardown: Rc<Cell<bool>>,
    fail_kind: Rc<Cell<Option<io::ErrorKind>>>,
    fail_once_pattern: Rc<RefCell<Option<String>>>,
    write_calls: Rc<Cell<usize>>,
}

impl Write for CleanupWriter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.write_calls.set(self.write_calls.get() + 1);
        let text = String::from_utf8_lossy(data).into_owned();
        if let Some(kind) = self.fail_kind.get() {
            return Err(io::Error::new(kind, "stream closed"));
        }
        let matched = self
            .fail_once_pattern
            .borrow()
            .as_deref()
            .is_some_and(|pattern| text.contains(pattern));
        if matched {
            self.fail_once_pattern.borrow_mut().take();
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "single-write-fail",
            ));
        }
        self.all_bytes.borrow_mut().extend_from_slice(data);
        if self.in_teardown.get() {
            self.teardown_bytes.borrow_mut().extend_from_slice(data);
            self.events.borrow_mut().push(format!("W:{text}"));
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(kind) = self.fail_kind.get() {
            return Err(io::Error::new(kind, "stream closed"));
        }
        Ok(())
    }
}

fn classify(outcome: &ExitResult) -> String {
    match outcome {
        ExitResult::Empty => "empty".into(),
        ExitResult::Value(value) => {
            if let Some(number) = value.downcast_ref::<i32>() {
                format!("int:{number}")
            } else {
                format!("other:{}", value.type_name())
            }
        }
        ExitResult::Error(error) => format!("err:{error}"),
    }
}

#[derive(Clone, PartialEq)]
struct SceneProps {
    events: Rc<RefCell<Vec<String>>>,
    cleanup_runs: Rc<Cell<usize>>,
    exit_error: bool,
}

#[component]
fn CleanupApp(props: SceneProps) -> Element {
    let app = use_app();
    let stdin = use_stdin();
    let events = props.events.clone();
    let cleanup_runs = props.cleanup_runs.clone();
    let exit_error = props.exit_error;
    use_hook(|| {
        let _ = stdin.set_raw_mode(true);
    });
    use_input(true, move |_| {
        if exit_error {
            app.exit_error(io::Error::other("app-failed"));
        } else {
            app.exit(Ok(7));
        }
        app.exit(Ok(99));
    });
    use_paste(true, |_| {});
    use_drop(move || {
        cleanup_runs.set(cleanup_runs.get() + 1);
        events.borrow_mut().push("CLEANUP".into());
    });
    rsx! { text { "ready" } }
}

fn run_case(
    name: &str,
    exit_error: bool,
    fail_kind: Option<io::ErrorKind>,
    fail_once: Option<&str>,
) -> io::Result<String> {
    let events = Rc::new(RefCell::new(Vec::new()));
    let cleanup_runs = Rc::new(Cell::new(0usize));
    let raw_disables = Rc::new(Cell::new(0usize));
    let writer = CleanupWriter {
        events: events.clone(),
        ..CleanupWriter::default()
    };
    let raw_events = events.clone();
    let raw_count = raw_disables.clone();
    let stdin_reader_dropped = Rc::new(Cell::new(false));
    struct DropReader(Rc<Cell<bool>>);
    impl io::Read for DropReader {
        fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
            Ok(0)
        }
    }
    impl Drop for DropReader {
        fn drop(&mut self) {
            self.0.set(true);
        }
    }
    let stdin =
        InputStream::with_raw_mode(DropReader(stdin_reader_dropped.clone()), move |enabled| {
            if !enabled {
                raw_count.set(raw_count.get() + 1);
                raw_events.borrow_mut().push("RAW_OFF".into());
            }
            Ok(())
        });
    let options = Options {
        columns: 40,
        rows: 10,
        interactive: true,
        stdout_is_tty: true,
        alternate_screen: true,
        screen_reader: false,
        ..Options::default()
    }
    .with_kitty_keyboard(KittyKeyboardOptions::enabled());
    let mut renderer = Renderer::mount_with_streams(
        VirtualDom::new_with_props(
            CleanupApp,
            SceneProps {
                events: events.clone(),
                cleanup_runs: cleanup_runs.clone(),
                exit_error,
            },
        ),
        writer.clone(),
        stdin,
        io::sink(),
        options,
    )?;
    renderer.wait_until_render_flush()?;
    let mut waiter = renderer.exit_waiter();
    events.borrow_mut().clear();

    writer.in_teardown.set(true);
    writer.fail_kind.set(fail_kind);
    *writer.fail_once_pattern.borrow_mut() = fail_once.map(str::to_owned);

    renderer.input(Input::Key(Key::press(KeyCode::Char('x'))))?;
    let outcome = renderer.wait_until_exit()?;
    let writes_after = writer.write_calls.get();
    let raw_after = raw_disables.get();

    renderer.begin_unmount()?;
    let repeat_outcome = renderer.wait_until_exit()?;
    assert_eq!(classify(&outcome), classify(&repeat_outcome));
    let unmount_result = match renderer.unmount() {
        Ok(code) => format!("int:{code}"),
        Err(err) => format!("err:{err}"),
    };
    assert_eq!(unmount_result, classify(&outcome));
    let waiter_result = match Pin::new(&mut waiter).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(res) => classify(&res),
        Poll::Pending => "pending".into(),
    };
    assert_eq!(waiter_result, classify(&outcome));

    let repeat_writes = writer.write_calls.get() - writes_after;
    let repeat_raw = raw_disables.get() - raw_after;
    let ev = events.borrow();
    let cleanup_pos = ev.iter().position(|e| e == "CLEANUP");
    let alt_pos = ev.iter().position(|e| e.contains("\x1b[?1049l"));
    let cleanup_before_alt = matches!((cleanup_pos, alt_pos), (Some(c), Some(a)) if c < a);
    let listeners_after = usize::from(!stdin_reader_dropped.get());
    let all_bytes = String::from_utf8_lossy(&writer.all_bytes.borrow()).into_owned();
    let teardown = String::from_utf8_lossy(&writer.teardown_bytes.borrow()).into_owned();
    Ok(format!(
        "{name}\0{}\0{}\0{}\0{}\0{listeners_after}\0{repeat_writes}\0{repeat_raw}\0{teardown}\0{all_bytes}",
        classify(&outcome),
        raw_disables.get(),
        cleanup_runs.get(),
        usize::from(cleanup_before_alt),
    ))
}

pub(super) fn run_pty_signal() -> io::Result<()> {
    fn signal_app() -> Element {
        let app = use_app();
        use_input(true, |_| {});
        use_paste(true, |_| {});
        use_drop(move || {
            app.log_error("CLEANUP");
        });
        rsx! { text { "ready-sig" } }
    }
    let options = Options {
        columns: 0,
        rows: 0,
        interactive: true,
        stdout_is_tty: true,
        alternate_screen: true,
        screen_reader: false,
        ..Options::default()
    }
    .with_kitty_keyboard(KittyKeyboardOptions::enabled());
    let _ = dioxus_tui::runtime::run_with_options(signal_app, options)?;
    Ok(())
}

pub(super) fn run() -> io::Result<()> {
    let records = [
        run_case("normal-value", false, None, None)?,
        run_case("normal-error", true, None, None)?,
        run_case(
            "destroyed-writer-value",
            false,
            Some(io::ErrorKind::BrokenPipe),
            None,
        )?,
        run_case(
            "destroyed-writer-error",
            true,
            Some(io::ErrorKind::BrokenPipe),
            None,
        )?,
        run_case(
            "ended-writer-value",
            false,
            Some(io::ErrorKind::WriteZero),
            None,
        )?,
        run_case("failed-kitty-write-value", false, None, Some("\x1b[<u"))?,
    ];
    io::stdout().write_all(records.join("\x01").as_bytes())
}
