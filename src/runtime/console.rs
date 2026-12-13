use super::writers::{Channel, Message};
use crate::output::Options;
use dioxus_core::{
    dioxus_vdom::Runtime,
    prelude::{ErrorContext, ScopeId},
};
use std::{
    cell::{Cell, RefCell},
    fmt,
    io::{self, Write},
    rc::{Rc, Weak},
};

// [spec:dtui:req:ink.host.console]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleStream {
    Stdout,
    Stderr,
}

impl ConsoleStream {
    pub const fn writer(self) -> ConsoleWriter {
        ConsoleWriter(self)
    }

    fn channel(self) -> Channel {
        match self {
            Self::Stdout => Channel::Stdout,
            Self::Stderr => Channel::Stderr,
        }
    }
}

// [spec:dtui:req:ink.host.console]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsoleWriter(ConsoleStream);

impl ConsoleWriter {
    pub const fn stdout() -> Self {
        Self(ConsoleStream::Stdout)
    }

    pub const fn stderr() -> Self {
        Self(ConsoleStream::Stderr)
    }
}

impl Write for ConsoleWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        console_write(self.0, buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Clone)]
struct Route {
    logs: Rc<RefCell<Vec<Message>>>,
    runtime: Weak<Runtime>,
    active: Rc<Cell<bool>>,
    suspended: Rc<Cell<bool>>,
}

impl Route {
    fn has_root_error(&self) -> bool {
        self.runtime
            .upgrade()
            .and_then(|runtime| runtime.has_context::<ErrorContext>(ScopeId::ROOT_ERROR_BOUNDARY))
            .and_then(|context| context.error())
            .is_some()
    }

    fn send(&self, stream: ConsoleStream, data: &[u8]) {
        if !self.active.get() || self.suspended.get() {
            return;
        }
        if stream == ConsoleStream::Stderr && data.starts_with(b"The above error occurred") {
            return;
        }
        self.logs.borrow_mut().push(Message::Bytes {
            channel: stream.channel(),
            data: data.to_vec(),
            restore: true,
        });
    }
}

#[derive(Clone)]
enum Target {
    Renderer(Route),
    Sink(Rc<RefCell<dyn FnMut(ConsoleStream, &[u8])>>),
}

struct Entry {
    id: u64,
    target: Target,
}

#[derive(Default)]
struct Stack {
    next_id: u64,
    entries: Vec<Entry>,
}

impl Stack {
    fn push(&mut self, target: Target) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.entries.push(Entry { id, target });
        id
    }

    fn remove(&mut self, id: u64) {
        if let Some(pos) = self.entries.iter().rposition(|entry| entry.id == id) {
            self.entries.remove(pos);
        }
    }

    fn active_target(&self) -> Option<Target> {
        for entry in self.entries.iter().rev() {
            match &entry.target {
                Target::Renderer(route) if !route.active.get() || route.has_root_error() => {
                    continue;
                }
                target => return Some(target.clone()),
            }
        }
        None
    }
}

thread_local! {
    static CONSOLE: RefCell<Stack> = RefCell::new(Stack::default());
}

struct SinkGuard {
    id: u64,
}

impl Drop for SinkGuard {
    fn drop(&mut self) {
        CONSOLE.with(|stack| stack.borrow_mut().remove(self.id));
    }
}

/// Thread-local sink active until `action` returns or unwinds.
// [spec:dtui:req:ink.host.console]
pub fn with_console_sink<R>(
    sink: impl FnMut(ConsoleStream, &[u8]) + 'static,
    action: impl FnOnce() -> R,
) -> R {
    let target = Target::Sink(Rc::new(RefCell::new(sink)));
    let id = CONSOLE.with(|stack| stack.borrow_mut().push(target));
    let _guard = SinkGuard { id };
    action()
}

// [spec:dtui:req:ink.host.console]
pub fn console_write(stream: ConsoleStream, data: impl AsRef<[u8]>) {
    let data = data.as_ref();
    let target = CONSOLE.with(|stack| stack.borrow().active_target());
    match target {
        Some(Target::Renderer(route)) => route.send(stream, data),
        Some(Target::Sink(sink)) => {
            if let Ok(mut callback) = sink.try_borrow_mut() {
                callback(stream, data);
            }
        }
        None => match stream {
            ConsoleStream::Stdout => {
                let mut out = io::stdout();
                let _ = out.write_all(data);
                let _ = out.flush();
            }
            ConsoleStream::Stderr => {
                let mut err = io::stderr();
                let _ = err.write_all(data);
                let _ = err.flush();
            }
        },
    }
}

fn console_line(stream: ConsoleStream, message: impl fmt::Display) {
    let line = format!("{message}\n");
    console_write(stream, line.as_bytes());
}

// [spec:dtui:req:ink.host.console]
pub fn console_log(message: impl fmt::Display) {
    console_line(ConsoleStream::Stdout, message);
}

pub fn console_info(message: impl fmt::Display) {
    console_line(ConsoleStream::Stdout, message);
}

pub fn console_debug(message: impl fmt::Display) {
    console_line(ConsoleStream::Stdout, message);
}

pub fn console_warn(message: impl fmt::Display) {
    console_line(ConsoleStream::Stderr, message);
}

// [spec:dtui:req:ink.host.console]
pub fn console_error(message: impl fmt::Display) {
    console_line(ConsoleStream::Stderr, message);
}

// [spec:dtui:req:ink.host.console]
pub(super) struct Patch {
    id: Option<u64>,
    active: Rc<Cell<bool>>,
    suspended: Rc<Cell<bool>>,
}

impl Patch {
    pub(super) fn install(
        options: Options,
        logs: Rc<RefCell<Vec<Message>>>,
        runtime: Weak<Runtime>,
    ) -> Self {
        let active = Rc::new(Cell::new(true));
        let suspended = Rc::new(Cell::new(false));
        if !options.patch_console || options.debug {
            return Self {
                id: None,
                active,
                suspended,
            };
        }
        let route = Route {
            logs,
            runtime,
            active: active.clone(),
            suspended: suspended.clone(),
        };
        let id = CONSOLE.with(|stack| stack.borrow_mut().push(Target::Renderer(route)));
        Self {
            id: Some(id),
            active,
            suspended,
        }
    }

    pub(super) fn set_suspended(&self, suspended: bool) {
        if self.id.is_some() {
            self.suspended.set(suspended);
        }
    }

    pub(super) fn restore(&mut self) {
        self.active.set(false);
        if let Some(id) = self.id.take() {
            CONSOLE.with(|stack| stack.borrow_mut().remove(id));
        }
    }
}

impl Drop for Patch {
    fn drop(&mut self) {
        self.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    #[derive(Default, Clone)]
    struct Pipe(Rc<RefCell<Vec<u8>>>);

    impl Write for Pipe {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.borrow_mut().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn view() -> Element {
        use_cursor(Some((1, 0)));
        use_drop(|| {
            console_log("cleanup-out");
            console_error("cleanup-err");
        });
        rsx! { text { "live" } }
    }

    // [spec:dtui:req:ink.host.console/test]
    #[test]
    fn console_routing_covers_modes_and_restoration() -> Result<(), String> {
        #[derive(Clone, Copy)]
        struct Case {
            name: &'static str,
            interactive: bool,
            patch_console: bool,
            debug: bool,
        }

        struct Trace {
            case: Case,
            live_out: String,
            live_err: String,
            unmount_out: String,
            unmount_err: String,
            after_out: String,
            after_err: String,
            prior: Vec<(ConsoleStream, String)>,
        }

        fn run(case: Case) -> Trace {
            let prior = Rc::new(RefCell::new(Vec::new()));
            let sink = prior.clone();
            with_console_sink(
                move |stream, data| {
                    sink.borrow_mut()
                        .push((stream, String::from_utf8_lossy(data).into_owned()));
                },
                || {
                    console_log("before-out");
                    console_error("before-err");
                    let out = Pipe::default();
                    let err = Pipe::default();
                    let options = Options {
                        columns: 20,
                        rows: 6,
                        interactive: case.interactive,
                        stdout_is_tty: case.interactive,
                        patch_console: case.patch_console,
                        debug: case.debug,
                        screen_reader: false,
                        ..Options::default()
                    };
                    let mut renderer = Renderer::mount_with_streams(
                        VirtualDom::new(view),
                        out.clone(),
                        io::empty(),
                        err.clone(),
                        options,
                    )
                    .unwrap();
                    out.0.borrow_mut().clear();
                    err.0.borrow_mut().clear();

                    console_log("hello");
                    console_info("info");
                    console_error("oops");
                    console_warn("warn");
                    console_error("The above error occurred in <View>");
                    renderer.render().unwrap();
                    let live_out = String::from_utf8(out.0.take()).unwrap();
                    let live_err = String::from_utf8(err.0.take()).unwrap();

                    renderer.unmount().unwrap();
                    let unmount_out = String::from_utf8(out.0.take()).unwrap();
                    let unmount_err = String::from_utf8(err.0.take()).unwrap();

                    console_log("after-out");
                    console_error("after-err");
                    let after_out = String::from_utf8(out.0.take()).unwrap();
                    let after_err = String::from_utf8(err.0.take()).unwrap();

                    Trace {
                        case,
                        live_out,
                        live_err,
                        unmount_out,
                        unmount_err,
                        after_out,
                        after_err,
                        prior: prior.take(),
                    }
                },
            )
        }

        fn check(
            Trace {
                case,
                live_out,
                live_err,
                unmount_out,
                unmount_err,
                after_out,
                after_err,
                prior,
            }: Trace,
        ) -> Result<(), String> {
            let patched = case.patch_console && !case.debug;
            if !after_out.is_empty() || !after_err.is_empty() {
                return Err(format!(
                    "{}: bytes after unmount {:?} {:?}",
                    case.name, after_out, after_err
                ));
            }
            if !unmount_err.is_empty() {
                return Err(format!(
                    "{}: unexpected unmount stderr {:?}",
                    case.name, unmount_err
                ));
            }
            if patched {
                let expected_prior = vec![
                    (ConsoleStream::Stdout, "before-out\n".into()),
                    (ConsoleStream::Stderr, "before-err\n".into()),
                    (ConsoleStream::Stdout, "cleanup-out\n".into()),
                    (ConsoleStream::Stderr, "cleanup-err\n".into()),
                    (ConsoleStream::Stdout, "after-out\n".into()),
                    (ConsoleStream::Stderr, "after-err\n".into()),
                ];
                if prior != expected_prior {
                    return Err(format!(
                        "{}: prior mismatch {:?} != {:?}",
                        case.name, prior, expected_prior
                    ));
                }
                if live_err != "oops\nwarn\n" {
                    return Err(format!("{}: stderr mismatch {:?}", case.name, live_err));
                }
                if case.interactive {
                    if !live_out.contains("hello\n")
                        || !live_out.contains("info\n")
                        || !live_out.contains("\x1b[?2026h")
                        || !live_out.contains("live")
                        || !live_out.contains("\x1b[1C\x1b[?25h")
                    {
                        return Err(format!("{}: interactive stdout {:?}", case.name, live_out));
                    }
                } else if live_out != "hello\ninfo\n" || unmount_out != "live\n" {
                    return Err(format!(
                        "{}: pipe stdout {:?} unmount {:?}",
                        case.name, live_out, unmount_out
                    ));
                }
            } else {
                let expected_prior = vec![
                    (ConsoleStream::Stdout, "before-out\n".into()),
                    (ConsoleStream::Stderr, "before-err\n".into()),
                    (ConsoleStream::Stdout, "hello\n".into()),
                    (ConsoleStream::Stdout, "info\n".into()),
                    (ConsoleStream::Stderr, "oops\n".into()),
                    (ConsoleStream::Stderr, "warn\n".into()),
                    (
                        ConsoleStream::Stderr,
                        "The above error occurred in <View>\n".into(),
                    ),
                    (ConsoleStream::Stdout, "cleanup-out\n".into()),
                    (ConsoleStream::Stderr, "cleanup-err\n".into()),
                    (ConsoleStream::Stdout, "after-out\n".into()),
                    (ConsoleStream::Stderr, "after-err\n".into()),
                ];
                if prior != expected_prior {
                    return Err(format!(
                        "{}: unpatched prior mismatch {:?}",
                        case.name, prior
                    ));
                }
                if !live_err.is_empty() {
                    return Err(format!(
                        "{}: unpatched leaked to stderr {:?}",
                        case.name, live_err
                    ));
                }
                if live_out.contains("hello") || live_out.contains("info") {
                    return Err(format!(
                        "{}: unpatched leaked to stdout {:?}",
                        case.name, live_out
                    ));
                }
            }
            Ok(())
        }

        for case in [
            Case {
                name: "interactive-default",
                interactive: true,
                patch_console: true,
                debug: false,
            },
            Case {
                name: "pipe-default",
                interactive: false,
                patch_console: true,
                debug: false,
            },
            Case {
                name: "opt-out",
                interactive: true,
                patch_console: false,
                debug: false,
            },
            Case {
                name: "debug-interactive",
                interactive: true,
                patch_console: true,
                debug: true,
            },
            Case {
                name: "debug-pipe",
                interactive: false,
                patch_console: true,
                debug: true,
            },
        ] {
            check(run(case))?;
        }
        Ok(())
    }

    #[test]
    fn drop_and_suspend_and_writer_respect_console_lifecycle() {
        let prior = Rc::new(RefCell::new(Vec::new()));
        let sink = prior.clone();
        with_console_sink(
            move |stream, data| {
                sink.borrow_mut()
                    .push((stream, String::from_utf8_lossy(data).into_owned()));
            },
            || {
                let out = Pipe::default();
                let err = Pipe::default();
                let options = Options {
                    interactive: true,
                    stdout_is_tty: true,
                    screen_reader: false,
                    ..Options::default()
                };
                let mut renderer = Renderer::mount_with_streams(
                    VirtualDom::new(view),
                    out.clone(),
                    io::empty(),
                    err.clone(),
                    options,
                )
                .unwrap();
                out.0.borrow_mut().clear();

                renderer
                    .suspend(|| {
                        console_log("suppressed-out");
                        console_error("suppressed-err");
                    })
                    .unwrap();
                let mut writer = ConsoleWriter::stdout();
                writeln!(writer, "resumed").unwrap();
                renderer.render().unwrap();
                let stdout_text = String::from_utf8(out.0.take()).unwrap();
                assert!(!stdout_text.contains("suppressed-out"));
                assert!(stdout_text.contains("resumed\n"));
                assert!(err.0.borrow().is_empty());

                drop(renderer);
                console_debug("post-drop");
            },
        );
        assert_eq!(
            prior.take(),
            vec![
                (ConsoleStream::Stdout, "cleanup-out\n".into()),
                (ConsoleStream::Stderr, "cleanup-err\n".into()),
                (ConsoleStream::Stdout, "post-drop\n".into()),
            ]
        );
    }

    #[test]
    fn root_error_restores_prior_console_before_cleanup() {
        #[component]
        fn Leaf(fail: bool) -> Element {
            if fail {
                Err(ErrorReport::bare("boom"))?;
            }
            rsx! { text { "ok" } }
        }

        fn failing() -> Element {
            let mut fail = use_signal(|| false);
            use_input(true, move |_| fail.set(true));
            use_drop(|| {
                console_log("error-cleanup");
            });
            rsx! { Leaf { fail: fail() } }
        }

        let prior = Rc::new(RefCell::new(Vec::new()));
        let sink = prior.clone();
        with_console_sink(
            move |stream, data| {
                sink.borrow_mut()
                    .push((stream, String::from_utf8_lossy(data).into_owned()));
            },
            || {
                let out = Pipe::default();
                let mut renderer = Renderer::mount_with_streams(
                    VirtualDom::new(failing),
                    out.clone(),
                    io::empty(),
                    io::sink(),
                    Options {
                        interactive: false,
                        screen_reader: false,
                        ..Options::default()
                    },
                )
                .unwrap();
                renderer
                    .input(Input::Key(Key::press(KeyCode::Char('x'))))
                    .unwrap();
                let _ = renderer.unmount();
                console_log("after-error");
            },
        );
        assert_eq!(
            prior.take(),
            vec![
                (ConsoleStream::Stdout, "error-cleanup\n".into()),
                (ConsoleStream::Stdout, "after-error\n".into()),
            ]
        );
    }
}
