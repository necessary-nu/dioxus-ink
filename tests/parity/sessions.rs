use dioxus_tui::prelude::*;
use std::{
    cell::RefCell,
    collections::VecDeque,
    env,
    io::{self, Read, Write},
    process::Command,
    rc::Rc,
    time::Duration,
};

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

#[derive(Props, Clone, PartialEq)]
struct PanelProps {
    label: String,
    events: Rc<RefCell<Vec<String>>>,
}

fn use_panel(
    kind: &'static str,
    prefix: &'static str,
    label: &str,
    events: &Rc<RefCell<Vec<String>>>,
) -> Element {
    let mut count = use_signal(|| 0usize);
    let id = use_hook(|| {
        events.borrow_mut().push(format!("init:{kind}:{label}"));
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

fn counter_view(props: PanelProps) -> Element {
    use_panel("counter", "C", &props.label, &props.events)
}

fn other_view(props: PanelProps) -> Element {
    use_panel("other", "O", &props.label, &props.events)
}

fn counter_root(label: &str, events: &Rc<RefCell<Vec<String>>>) -> Root {
    Root::with_props(
        counter_view,
        PanelProps {
            label: label.to_owned(),
            events: events.clone(),
        },
    )
}

fn other_root(label: &str, events: &Rc<RefCell<Vec<String>>>) -> Root {
    Root::with_props(
        other_view,
        PanelProps {
            label: label.to_owned(),
            events: events.clone(),
        },
    )
}

fn run_debug_scenario() -> io::Result<String> {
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
    let r1 = raw1.clone();
    let r2 = raw2.clone();
    let r3 = raw3.clone();

    let opts_debug = Options {
        columns: 30,
        rows: 10,
        interactive: true,
        debug: true,
        screen_reader: false,
        ..Options::default()
    };
    let opts_ignored = Options {
        columns: 30,
        rows: 10,
        interactive: false,
        debug: false,
        screen_reader: false,
        ..Options::default()
    };

    let mut chunks = Vec::new();
    let take_out = |out: &SharedOutput<Vec<u8>>| {
        let mut buf = out.borrow_mut();
        String::from_utf8(std::mem::take(&mut *buf)).unwrap()
    };

    let first = render_with_streams(
        counter_root("a", &events),
        stdout.clone(),
        InputStream::with_raw_mode(reader1.clone(), move |on| {
            r1.borrow_mut().push(on);
            Ok(())
        }),
        stderr1.clone(),
        opts_debug,
    )?;
    chunks.push(take_out(&stdout));

    reader1.push(b"+");
    first.read_input()?;
    chunks.push(take_out(&stdout));

    let second = render_with_streams(
        counter_root("b", &events),
        stdout.clone(),
        InputStream::with_raw_mode(reader2.clone(), move |on| {
            r2.borrow_mut().push(on);
            Ok(())
        }),
        stderr2.clone(),
        opts_ignored,
    )?;
    chunks.push(take_out(&stdout));

    reader1.push(b"+");
    second.read_input()?;
    chunks.push(take_out(&stdout));

    reader2.push(b"+");
    second.read_input()?;
    chunks.push(take_out(&stdout));

    first.rerender(counter_root("c", &events))?;
    chunks.push(take_out(&stdout));

    second.rerender(counter_root("k", &events).with_key("reset"))?;
    chunks.push(take_out(&stdout));

    reader1.push(b"+");
    second.read_input()?;
    chunks.push(take_out(&stdout));

    first.rerender(other_root("x", &events))?;
    chunks.push(take_out(&stdout));

    reader1.push(b"+");
    first.read_input()?;
    chunks.push(take_out(&stdout));

    second.cleanup()?;
    chunks.push(take_out(&stdout));

    first.cleanup()?;
    second.cleanup()?;
    chunks.push(take_out(&stdout));

    reader1.push(b"+");
    first.read_input()?;
    chunks.push(take_out(&stdout));
    let exit1 = if first.wait_until_exit()?.is_empty() {
        "empty"
    } else {
        "other"
    };

    let third = render_with_streams(
        counter_root("fresh", &events),
        stdout.clone(),
        InputStream::with_raw_mode(reader3.clone(), move |on| {
            r3.borrow_mut().push(on);
            Ok(())
        }),
        stderr3,
        opts_debug,
    )?;
    chunks.push(take_out(&stdout));

    reader1.push(b"+");
    reader3.push(b"+");
    third.read_input()?;
    chunks.push(take_out(&stdout));

    third.cleanup()?;
    chunks.push(take_out(&stdout));
    let exit3 = if third.wait_until_exit()?.is_empty() {
        "empty"
    } else {
        "other"
    };

    let fmt_bools = |items: &[bool]| {
        items
            .iter()
            .map(|&v| if v { "1" } else { "0" })
            .collect::<Vec<_>>()
            .join(",")
    };
    let s1 = String::from_utf8(stderr1.borrow().clone()).unwrap();
    let s2 = String::from_utf8(stderr2.borrow().clone()).unwrap();
    Ok([
        chunks.join("\x02"),
        events.take().join(","),
        format!(
            "{}|{}|{}",
            fmt_bools(&raw1.take()),
            fmt_bools(&raw2.take()),
            fmt_bools(&raw3.take())
        ),
        format!("{s1}|{s2}"),
        format!("{exit1}|{exit3}"),
    ]
    .join("\x01"))
}

fn run_interactive_scenario() -> io::Result<String> {
    let stdout = SharedOutput::<Vec<u8>>::default();
    let events = Rc::new(RefCell::new(Vec::new()));
    let reader1 = QueueReader::default();
    let reader2 = QueueReader::default();
    let reader3 = QueueReader::default();

    let opts = Options {
        columns: 20,
        rows: 10,
        interactive: true,
        stdout_is_tty: true,
        debug: false,
        screen_reader: false,
        max_fps: 1000,
        ..Options::default()
    };

    let take_out = |out: &SharedOutput<Vec<u8>>| {
        let mut buf = out.borrow_mut();
        String::from_utf8(std::mem::take(&mut *buf)).unwrap()
    };

    let mut checkpoints = Vec::new();
    let first = render_with_streams(
        counter_root("t1", &events),
        stdout.clone(),
        InputStream::with_raw_mode(reader1.clone(), |_| Ok(())),
        io::sink(),
        opts,
    )?;
    first.wait_until_render_flush()?;
    checkpoints.push(take_out(&stdout));

    reader1.push(b"+");
    first.read_input()?;
    first.wait_until_render_flush()?;
    checkpoints.push(take_out(&stdout));

    let second = render_with_streams(
        counter_root("t2", &events),
        stdout.clone(),
        InputStream::with_raw_mode(reader2, |_| Ok(())),
        io::sink(),
        opts,
    )?;
    second.wait_until_render_flush()?;
    checkpoints.push(take_out(&stdout));

    second.clear()?;
    checkpoints.push(take_out(&stdout));

    first.rerender(counter_root("t2", &events))?;
    first.wait_until_render_flush()?;
    checkpoints.push(take_out(&stdout));

    second.cleanup()?;
    checkpoints.push(take_out(&stdout));

    first.cleanup()?;
    checkpoints.push(take_out(&stdout));

    let third = render_with_streams(
        counter_root("t3", &events),
        stdout.clone(),
        InputStream::with_raw_mode(reader3.clone(), |_| Ok(())),
        io::sink(),
        opts,
    )?;
    third.wait_until_render_flush()?;
    checkpoints.push(take_out(&stdout));

    reader3.push(b"+");
    third.read_input()?;
    third.tick(Duration::from_millis(5))?;
    third.wait_until_render_flush()?;
    checkpoints.push(take_out(&stdout));

    third.cleanup()?;
    checkpoints.push(take_out(&stdout));

    Ok([checkpoints.join("\x02"), events.take().join(",")].join("\x01"))
}

fn run_child() -> io::Result<()> {
    let debug = run_debug_scenario()?;
    let interactive = run_interactive_scenario()?;
    io::stdout().write_all([debug, interactive].join("\0").as_bytes())
}

pub(super) fn run() -> io::Result<()> {
    if env::args().nth(2).as_deref() == Some("child") {
        return run_child();
    }
    let output = Command::new(env::current_exe()?)
        .args(["sessions", "child"])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "sessions child failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    let payload = String::from_utf8(output.stdout).map_err(io::Error::other)?;
    let warnings = String::from_utf8(output.stderr).map_err(io::Error::other)?;
    io::stdout().write_all([payload, warnings].join("\0").as_bytes())
}
