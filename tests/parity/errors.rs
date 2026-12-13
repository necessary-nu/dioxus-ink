use dioxus_ink::prelude::*;
use std::{
    cell::RefCell,
    io::{self, Write},
    path::PathBuf,
    rc::Rc,
};

#[derive(Clone, Default)]
struct Capture(Rc<RefCell<Vec<u8>>>);

impl Write for Capture {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn file_url(name: &str) -> String {
    let path: PathBuf = std::env::current_dir().unwrap().join(name);
    let mut encoded = String::from("file://");
    for byte in path.to_string_lossy().as_bytes() {
        match *byte {
            b' ' => encoded.push_str("%20"),
            b'#' => encoded.push_str("%23"),
            b'?' => encoded.push_str("%3F"),
            b'%' => encoded.push_str("%25"),
            other => encoded.push(char::from(other)),
        }
    }
    encoded
}

fn clock_report(message: &str) -> ErrorReport {
    let url = file_url("clock.txt");
    let stack = format!("Error: {message}\n    at Failing ({url}:5:7)\n    at Parent ({url}:4:1)");
    ErrorReport::from_stack(message, &stack)
}

#[derive(Clone, PartialEq)]
struct CaughtProps {
    fail_on_mount: bool,
    events: Rc<RefCell<Vec<String>>>,
    context: Rc<RefCell<String>>,
}

#[component]
fn CaughtFailing(fail: bool) -> Element {
    if fail {
        return Err(clock_report("caught boom").into());
    }
    rsx! { text { "ok" } }
}

#[component]
fn CaughtParent(fail: bool) -> Element {
    rsx! { CaughtFailing { fail } }
}

#[component]
fn CaughtScene(props: CaughtProps) -> Element {
    let mut fail = use_signal(|| props.fail_on_mount);
    let events = props.events.clone();
    let context = props.context.clone();
    use_input(true, move |_| fail.set(true));
    use_drop(move || events.borrow_mut().push("cleanup".into()));
    rsx! {
        ErrorBoundary {
            handle_error: move |errors: ErrorContext| {
                let text = errors
                    .error()
                    .map(|err| {
                        let report = ErrorReport::from_captured(&err);
                        let ctx = report
                            .component_stack
                            .iter()
                            .take(2)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(">");
                        *context.borrow_mut() = ctx;
                        format!("caught:{}", report.message)
                    })
                    .unwrap_or_default();
                rsx! { text { "{text}" } }
            },
            CaughtParent { fail: fail() }
        }
    }
}

#[derive(Clone, PartialEq)]
struct MountUncaughtProps {
    events: Rc<RefCell<Vec<String>>>,
}

#[component]
fn MountFailing() -> Element {
    Err(clock_report("mount boom").into())
}

#[component]
fn MountParent(props: MountUncaughtProps) -> Element {
    let events = props.events.clone();
    use_drop(move || events.borrow_mut().push("parent-cleanup".into()));
    rsx! { MountFailing {} }
}

#[derive(Clone, PartialEq)]
struct UpdateUncaughtProps {
    events: Rc<RefCell<Vec<String>>>,
}

#[component]
fn UpdateSibling(events: Rc<RefCell<Vec<String>>>) -> Element {
    use_drop(move || events.borrow_mut().push("sibling-cleanup".into()));
    rsx! { text { "alive" } }
}

#[component]
fn UpdateFailing(fail: bool) -> Element {
    if fail {
        return Err(clock_report("update boom").into());
    }
    rsx! { text { "ready" } }
}

#[component]
fn UpdateParent(props: UpdateUncaughtProps) -> Element {
    let mut fail = use_signal(|| false);
    use_input(true, move |_| fail.set(true));
    let events = props.events.clone();
    use_drop(move || events.borrow_mut().push("parent-cleanup".into()));
    rsx! {
        column {
            UpdateSibling { events: props.events.clone() }
            UpdateFailing { fail: fail() }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum VariantKind {
    Unparsed,
    Bare,
    Multiline,
    Reader,
}

#[component]
fn VariantScene(kind: VariantKind) -> Element {
    let report = match kind {
        VariantKind::Unparsed => ErrorReport::from_stack(
            "native err",
            "Error: native err\n    at native\n    at Failing (missing.js:9:4)",
        ),
        VariantKind::Bare => ErrorReport::bare("bare"),
        VariantKind::Multiline => ErrorReport::from_stack(
            "line1\nline2",
            "Error: line1\nline2\n    at Multi (missing.js:3:2)",
        ),
        VariantKind::Reader => clock_report("boom"),
    };
    Err(report.into())
}

fn push_record(records: &mut Vec<String>, out: &str, exit: &str, context: &str, events: &[String]) {
    records.push(format!(
        "{out}\x01{exit}\x01{context}\x01{}",
        events.join(",")
    ));
}

pub(super) fn run() -> io::Result<()> {
    let mut records = Vec::new();

    for fail_on_mount in [true, false] {
        for debug in [false, true] {
            for interactive in [false, true] {
                let out = Capture::default();
                let events = Rc::new(RefCell::new(Vec::new()));
                let context = Rc::new(RefCell::new(String::new()));
                let options = Options {
                    columns: 60,
                    rows: 24,
                    interactive,
                    stdout_is_tty: interactive,
                    debug,
                    screen_reader: false,
                    ..Options::default()
                };
                let dom = VirtualDom::new_with_props(
                    CaughtScene,
                    CaughtProps {
                        fail_on_mount,
                        events: events.clone(),
                        context: context.clone(),
                    },
                );
                let mut renderer = Renderer::mount(dom, out.clone(), options)?;
                if !fail_on_mount {
                    renderer.input(Input::Key(Key::press(KeyCode::Char('x'))))?;
                }
                let exit = match renderer.unmount() {
                    Ok(_) => "ok".to_owned(),
                    Err(e) => format!("err:{e}"),
                };
                events.borrow_mut().push(format!("settled:{exit}"));
                let bytes = String::from_utf8(out.0.borrow().clone()).unwrap();
                push_record(
                    &mut records,
                    &bytes,
                    &exit,
                    &context.borrow(),
                    &events.borrow(),
                );
            }
        }
    }

    for debug in [false, true] {
        for interactive in [false, true] {
            let out = Capture::default();
            let events = Rc::new(RefCell::new(Vec::new()));
            let options = Options {
                columns: 60,
                rows: 24,
                interactive,
                stdout_is_tty: interactive,
                debug,
                screen_reader: false,
                ..Options::default()
            };
            let dom = VirtualDom::new_with_props(
                MountParent,
                MountUncaughtProps {
                    events: events.clone(),
                },
            );
            let mut renderer = Renderer::mount(dom, out.clone(), options)?;
            let exit = match renderer.wait_until_exit()? {
                ExitResult::Error(e) => format!("err:{e}"),
                other => format!("unexpected:{other:?}"),
            };
            events.borrow_mut().push(format!("settled:{exit}"));
            let _ = renderer.unmount();
            let bytes = String::from_utf8(out.0.borrow().clone()).unwrap();
            push_record(&mut records, &bytes, &exit, "", &events.borrow());
        }
    }

    for debug in [false, true] {
        for interactive in [false, true] {
            let out = Capture::default();
            let events = Rc::new(RefCell::new(Vec::new()));
            let options = Options {
                columns: 60,
                rows: 24,
                interactive,
                stdout_is_tty: interactive,
                debug,
                screen_reader: false,
                ..Options::default()
            };
            let dom = VirtualDom::new_with_props(
                UpdateParent,
                UpdateUncaughtProps {
                    events: events.clone(),
                },
            );
            let mut renderer = Renderer::mount(dom, out.clone(), options)?;
            renderer.input(Input::Key(Key::press(KeyCode::Char('x'))))?;
            let exit = match renderer.wait_until_exit()? {
                ExitResult::Error(e) => format!("err:{e}"),
                other => format!("unexpected:{other:?}"),
            };
            events.borrow_mut().push(format!("settled:{exit}"));
            let _ = renderer.unmount();
            let bytes = String::from_utf8(out.0.borrow().clone()).unwrap();
            push_record(&mut records, &bytes, &exit, "", &events.borrow());
        }
    }

    for kind in [
        VariantKind::Unparsed,
        VariantKind::Bare,
        VariantKind::Multiline,
        VariantKind::Reader,
    ] {
        let out = Capture::default();
        let options = Options {
            columns: 60,
            rows: 24,
            interactive: false,
            stdout_is_tty: false,
            debug: false,
            screen_reader: kind == VariantKind::Reader,
            ..Options::default()
        };
        let dom = VirtualDom::new_with_props(VariantScene, VariantSceneProps { kind });
        let mut renderer = Renderer::mount(dom, out.clone(), options)?;
        let exit = match renderer.wait_until_exit()? {
            ExitResult::Error(e) => format!("err:{e}"),
            other => format!("unexpected:{other:?}"),
        };
        let _ = renderer.unmount();
        let bytes = String::from_utf8(out.0.borrow().clone()).unwrap();
        push_record(&mut records, &bytes, &exit, "", &[]);
    }

    io::stdout().write_all(records.join("\0").as_bytes())
}
