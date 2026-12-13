use super::*;
use crate::prelude::*;
use std::{collections::VecDeque, io::Read};

#[derive(Clone, Default)]
struct QueueReader(Rc<RefCell<VecDeque<u8>>>);

impl QueueReader {
    fn push(&self, data: &[u8]) {
        self.0.borrow_mut().extend(data);
    }
}

impl Read for QueueReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut queue = self.0.borrow_mut();
        let count = queue.len().min(buf.len());
        for slot in buf.iter_mut().take(count) {
            *slot = queue.pop_front().unwrap();
        }
        Ok(count)
    }
}

struct WarningGuard;

impl WarningGuard {
    fn capture() -> (Self, Rc<RefCell<Vec<u8>>>) {
        let buf = Rc::new(RefCell::new(Vec::new()));
        TEST_WARNING_SINK.with(|sink| {
            *sink.borrow_mut() = Some(buf.clone());
        });
        (Self, buf)
    }
}

impl Drop for WarningGuard {
    fn drop(&mut self) {
        TEST_WARNING_SINK.with(|sink| {
            *sink.borrow_mut() = None;
        });
    }
}

#[derive(Props, Clone, PartialEq)]
struct PanelProps {
    label: String,
    events: Rc<RefCell<Vec<String>>>,
}

fn use_panel_counter(
    kind: &'static str,
    prefix: &'static str,
    label: &str,
    events: &Rc<RefCell<Vec<String>>>,
) -> Element {
    let mut count = use_signal(|| 0usize);
    let id = use_hook(|| {
        events.borrow_mut().push(format!("mount:{kind}:{label}"));
        label.to_owned()
    });
    let drop_events = events.clone();
    use_drop(move || {
        drop_events.borrow_mut().push(format!("drop:{kind}:{id}"));
    });
    let input_events = events.clone();
    let current_label = label.to_owned();
    use_input(true, move |key| {
        if key.code == KeyCode::Char('+') {
            let next = *count.peek() + 1;
            count.set(next);
            input_events
                .borrow_mut()
                .push(format!("key:{kind}:{current_label}:{next}"));
        }
    });
    rsx! { text { "{prefix}:{label}:{count}" } }
}

fn counter_panel(props: PanelProps) -> Element {
    use_panel_counter("counter", "C", &props.label, &props.events)
}

fn other_panel(props: PanelProps) -> Element {
    use_panel_counter("other", "O", &props.label, &props.events)
}

fn counter_root(label: &str, events: &Rc<RefCell<Vec<String>>>) -> Root {
    Root::with_props(
        counter_panel,
        PanelProps {
            label: label.to_owned(),
            events: events.clone(),
        },
    )
}

fn other_root(label: &str, events: &Rc<RefCell<Vec<String>>>) -> Root {
    Root::with_props(
        other_panel,
        PanelProps {
            label: label.to_owned(),
            events: events.clone(),
        },
    )
}

// [spec:dtui:req:ink.runtime.sessions/test]
#[test]
fn reuse_rerender_cleanup_and_remount_match_ink_lifecycle() -> Result<(), String> {
    struct Trace {
        same_on_reuse: bool,
        same_after_remount: bool,
        warning_before_reuse: String,
        warning_on_reuse: String,
        warning_on_remount: String,
        stderr1: String,
        stderr2: String,
        frames: Vec<String>,
        events: Vec<String>,
        raw1: Vec<bool>,
        raw2: Vec<bool>,
        raw3: Vec<bool>,
        bytes_after_first_cleanup: usize,
        bytes_after_second_cleanup: usize,
        exit_empty: bool,
    }

    fn exercise(interactive: bool, debug: bool) -> Trace {
        let (_guard, warnings) = WarningGuard::capture();
        let stdout = SharedOutput::<Vec<u8>>::default();
        let stderr1 = SharedOutput::<Vec<u8>>::default();
        let stderr2 = SharedOutput::<Vec<u8>>::default();
        let stderr3 = SharedOutput::<Vec<u8>>::default();
        let events = Rc::new(RefCell::new(Vec::new()));
        let raw1 = Rc::new(RefCell::new(Vec::new()));
        let raw2 = Rc::new(RefCell::new(Vec::new()));
        let raw3 = Rc::new(RefCell::new(Vec::new()));

        let reader1 = QueueReader::default();
        let reader2 = QueueReader::default();
        let reader3 = QueueReader::default();
        let opts1 = Options {
            columns: 40,
            rows: 10,
            interactive,
            debug,
            max_fps: 1000,
            screen_reader: false,
            ..Options::default()
        };
        let opts2 = Options {
            columns: 40,
            rows: 10,
            interactive: !interactive,
            debug: !debug,
            screen_reader: false,
            ..Options::default()
        };
        let mount_raw = |label: &str,
                         reader: &QueueReader,
                         raw: &Rc<RefCell<Vec<bool>>>,
                         stderr: SharedOutput<Vec<u8>>,
                         opts: Options| {
            let log = raw.clone();
            let session = render_with_streams(
                counter_root(label, &events),
                stdout.clone(),
                InputStream::with_raw_mode(reader.clone(), move |on| {
                    log.borrow_mut().push(on);
                    Ok(())
                }),
                stderr,
                opts,
            )
            .unwrap();
            session.wait_until_render_flush().unwrap();
            session
        };

        fn send_plus(frames: &mut Vec<String>, reader: &QueueReader, session: &Session) {
            reader.push(b"+");
            session.read_input().unwrap();
            session.wait_until_render_flush().unwrap();
            frames.push(session.with_frame(|f| f.plain()));
        }

        let first = mount_raw("a", &reader1, &raw1, stderr1.clone(), opts1);

        let mut frames = vec![first.with_frame(|f| f.plain())];
        let warning_before_reuse = String::from_utf8(warnings.take()).unwrap();

        send_plus(&mut frames, &reader1, &first);

        let second = mount_raw("b", &reader2, &raw2, stderr2.clone(), opts2);

        let same_on_reuse = first.same_session(&second);
        let warning_on_reuse = String::from_utf8(warnings.take()).unwrap();
        frames.push(second.with_frame(|f| f.plain()));

        send_plus(&mut frames, &reader1, &second);

        first.rerender(counter_root("c", &events)).unwrap();
        first.wait_until_render_flush().unwrap();
        frames.push(first.with_frame(|f| f.plain()));

        second
            .rerender(counter_root("k", &events).with_key("reset"))
            .unwrap();
        second.wait_until_render_flush().unwrap();
        frames.push(second.with_frame(|f| f.plain()));

        send_plus(&mut frames, &reader1, &second);

        first.rerender(other_root("x", &events)).unwrap();
        first.wait_until_render_flush().unwrap();
        frames.push(first.with_frame(|f| f.plain()));

        send_plus(&mut frames, &reader1, &first);

        second.cleanup().unwrap();
        let bytes_after_first_cleanup = stdout.borrow().len();
        first.cleanup().unwrap();
        second.cleanup().unwrap();
        let bytes_after_second_cleanup = stdout.borrow().len();

        first
            .input(Input::Key(Key::press(KeyCode::Char('+'))))
            .unwrap();
        first.rerender(counter_root("ignored", &events)).unwrap();
        let exit_empty = first.wait_until_exit().unwrap().is_empty();

        let third = mount_raw("fresh", &reader3, &raw3, stderr3, opts1);

        let same_after_remount = first.same_session(&third);
        let warning_on_remount = String::from_utf8(warnings.take()).unwrap();
        frames.push(third.with_frame(|f| f.plain()));

        reader1.push(b"+");
        send_plus(&mut frames, &reader3, &third);
        third.cleanup().unwrap();

        Trace {
            same_on_reuse,
            same_after_remount,
            warning_before_reuse,
            warning_on_reuse,
            warning_on_remount,
            stderr1: String::from_utf8(stderr1.borrow().clone()).unwrap(),
            stderr2: String::from_utf8(stderr2.borrow().clone()).unwrap(),
            frames,
            events: events.take(),
            raw1: raw1.take(),
            raw2: raw2.take(),
            raw3: raw3.take(),
            bytes_after_first_cleanup,
            bytes_after_second_cleanup,
            exit_empty,
        }
    }

    fn verify(
        Trace {
            same_on_reuse,
            same_after_remount,
            warning_before_reuse,
            warning_on_reuse,
            warning_on_remount,
            stderr1,
            stderr2,
            frames,
            events,
            raw1,
            raw2,
            raw3,
            bytes_after_first_cleanup,
            bytes_after_second_cleanup,
            exit_empty,
        }: Trace,
    ) -> Result<(), String> {
        if !same_on_reuse || same_after_remount {
            return Err(format!(
                "session identity reuse={same_on_reuse} remount={same_after_remount}"
            ));
        }
        if !warning_before_reuse.is_empty()
            || warning_on_reuse != REUSE_WARNING
            || !warning_on_remount.is_empty()
        {
            return Err(format!(
                "warnings before={warning_before_reuse:?} reuse={warning_on_reuse:?} remount={warning_on_remount:?}"
            ));
        }
        if !stderr1.is_empty() || !stderr2.is_empty() {
            return Err(format!(
                "reuse warning leaked to custom stderr: {stderr1:?} / {stderr2:?}"
            ));
        }
        let expected_frames = [
            "C:a:0",
            "C:a:1",
            "C:b:1",
            "C:b:2",
            "C:c:2",
            "C:k:0",
            "C:k:1",
            "O:x:0",
            "O:x:1",
            "C:fresh:0",
            "C:fresh:1",
        ];
        if frames != expected_frames {
            return Err(format!("frames {frames:?} != {expected_frames:?}"));
        }
        let expected_events = [
            "mount:counter:a",
            "key:counter:a:1",
            "key:counter:b:2",
            "mount:counter:k",
            "drop:counter:a",
            "key:counter:k:1",
            "mount:other:x",
            "drop:counter:k",
            "key:other:x:1",
            "drop:other:x",
            "mount:counter:fresh",
            "key:counter:fresh:1",
            "drop:counter:fresh",
        ];
        if events != expected_events {
            return Err(format!("events {events:?} != {expected_events:?}"));
        }
        if raw1 != [true, false] || !raw2.is_empty() || raw3 != [true, false] {
            return Err(format!(
                "raw mode transitions {raw1:?} / {raw2:?} / {raw3:?}"
            ));
        }
        if bytes_after_first_cleanup != bytes_after_second_cleanup || !exit_empty {
            return Err(format!(
                "duplicate cleanup changed output {bytes_after_first_cleanup} -> {bytes_after_second_cleanup} or exit_empty={exit_empty}"
            ));
        }
        Ok(())
    }

    let modes = [(true, true), (true, false), (false, true)];
    for (interactive, debug) in modes {
        let trace = exercise(interactive, debug);
        verify(trace)?;
    }
    Ok(())
}

#[test]
fn clear_rerender_redraws_and_drop_unregisters() {
    let (_guard, warnings) = WarningGuard::capture();
    let stdout = SharedOutput::<Vec<u8>>::default();
    let draws = Rc::new(Cell::new(0usize));
    let count = draws.clone();
    let config = Options {
        columns: 20,
        rows: 5,
        interactive: true,
        screen_reader: false,
        max_fps: 1000,
        ..Options::default()
    }
    .with_on_render(move |_| count.set(count.get() + 1))
    .with_clock(|| Duration::from_secs(10));

    #[derive(Props, Clone, PartialEq)]
    struct LabelProps {
        text: &'static str,
    }
    fn label(props: LabelProps) -> Element {
        rsx! { text { "{props.text}" } }
    }

    let session = render(
        Root::with_props(label, LabelProps { text: "stay" }),
        stdout.clone(),
        config,
    )
    .unwrap();
    assert_eq!(draws.get(), 1);
    session.clear().unwrap();
    let after_clear = stdout.borrow().len();
    session
        .rerender(Root::with_props(label, LabelProps { text: "stay" }))
        .unwrap();
    session.wait_until_render_flush().unwrap();
    assert_eq!(draws.get(), 2);
    let redrawn = String::from_utf8(stdout.borrow()[after_clear..].to_vec()).unwrap();
    assert!(redrawn.contains("stay"), "expected redraw, got {redrawn:?}");

    drop(session);
    let remounted = render(
        Root::with_props(label, LabelProps { text: "again" }),
        stdout.clone(),
        Options::default(),
    )
    .unwrap();
    assert!(warnings.take().is_empty());
    assert_eq!(remounted.unmount().unwrap(), 0);
}

#[test]
fn renderer_mount_root_cleanup_and_error_unregister() {
    let (_guard, warnings) = WarningGuard::capture();
    let events = Rc::new(RefCell::new(Vec::new()));
    let bytes = SharedOutput::<Vec<u8>>::default();
    let mut renderer = Renderer::mount_root(
        counter_root("r1", &events),
        bytes.clone(),
        Options {
            columns: 30,
            rows: 5,
            interactive: false,
            debug: false,
            screen_reader: false,
            ..Options::default()
        },
    )
    .unwrap();
    renderer
        .input(Input::Key(Key::press(KeyCode::Char('+'))))
        .unwrap();
    renderer.rerender(counter_root("r2", &events)).unwrap();
    renderer.cleanup().unwrap();
    let len_after_first = bytes.borrow().len();
    renderer.cleanup().unwrap();
    assert_eq!(bytes.borrow().len(), len_after_first);
    assert_eq!(renderer.unmount().unwrap(), 0);
    assert_eq!(
        String::from_utf8(bytes.borrow().clone()).unwrap(),
        "C:r2:1\n"
    );

    fn fail_root() -> Element {
        Err(ErrorReport::new("boom").into())
    }
    let shared = SharedOutput::<Vec<u8>>::default();
    let failed = render(
        Root::component(fail_root),
        shared.clone(),
        Options::default(),
    )
    .unwrap();
    assert!(failed.exited());
    let fresh = render(
        Root::element(|| rsx! { text { "recovered" } }),
        shared.clone(),
        Options::default(),
    )
    .unwrap();
    assert!(warnings.take().is_empty());
    assert!(!failed.same_session(&fresh));
    fresh.cleanup().unwrap();
    assert!(
        String::from_utf8(shared.borrow().clone())
            .unwrap()
            .ends_with("recovered\n")
    );
}

#[test]
fn keyed_process_stdout_reuses_and_element_keys_reset() {
    let (_guard, warnings) = WarningGuard::capture();
    let shared = SharedOutput::<Vec<u8>>::default();
    let first = render(
        Root::element(|| rsx! { text { "one" } }).with_key("a"),
        KeyedOutput {
            key: OutputKey::ProcessStdout,
            writer: shared.clone(),
        },
        Options {
            debug: true,
            interactive: true,
            screen_reader: false,
            ..Options::default()
        },
    )
    .unwrap();
    let second = render(
        Root::element(|| rsx! { text { "two" } }).with_key("b"),
        KeyedOutput {
            key: OutputKey::ProcessStdout,
            writer: shared.clone(),
        },
        Options::default(),
    )
    .unwrap();
    assert!(first.same_session(&second));
    assert_eq!(String::from_utf8(warnings.take()).unwrap(), REUSE_WARNING);
    second.cleanup().unwrap();
    first.cleanup().unwrap();

    let third = render(
        Root::element(|| rsx! { text { "three" } }),
        KeyedOutput {
            key: OutputKey::ProcessStdout,
            writer: shared.clone(),
        },
        Options::default(),
    )
    .unwrap();
    assert!(!first.same_session(&third));
    assert!(warnings.take().is_empty());
    third.cleanup().unwrap();
}
