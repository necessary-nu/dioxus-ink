use super::input_chunks::json_string;
use dioxus_tui::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    io::{self, Read, Write},
    rc::Rc,
    time::Duration,
};

#[derive(Clone, Default)]
struct ChunkQueue(Rc<RefCell<VecDeque<Vec<u8>>>>);

impl ChunkQueue {
    fn push(&self, chunk: &str) {
        self.0.borrow_mut().push_back(chunk.as_bytes().to_vec());
    }
}

impl Read for ChunkQueue {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut queue = self.0.borrow_mut();
        let Some(front) = queue.front_mut() else {
            return Err(io::ErrorKind::WouldBlock.into());
        };
        let count = front.len().min(buf.len());
        buf[..count].copy_from_slice(&front[..count]);
        front.drain(..count);
        if front.is_empty() {
            queue.pop_front();
        }
        Ok(count)
    }
}

#[derive(Clone, Default)]
struct PasteModeCapture {
    pending: Rc<RefCell<String>>,
    modes: Rc<RefCell<Vec<&'static str>>>,
}

impl PasteModeCapture {
    fn summary(&self) -> String {
        self.modes.borrow().join(",")
    }
}

impl Write for PasteModeCapture {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let mut buffer = self.pending.borrow_mut();
        buffer.push_str(&String::from_utf8_lossy(data));
        let mut modes = self.modes.borrow_mut();
        let mut pos = 0;
        while let Some(rel) = buffer[pos..].find("\x1b[?2004") {
            let start = pos + rel;
            let bytes = buffer.as_bytes();
            let Some(&term) = bytes.get(start + 7) else {
                break;
            };
            match term {
                b'h' => modes.push("on"),
                b'l' => modes.push("off"),
                _ => {}
            }
            pos = start + 8;
        }
        if pos > 0 {
            buffer.drain(..pos);
        }
        if buffer.len() > 7 {
            let keep = buffer.len() - 7;
            let mut boundary = keep;
            while !buffer.is_char_boundary(boundary) {
                boundary += 1;
            }
            buffer.drain(..boundary);
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn format_key(key: &Key) -> String {
    let mut flags = Vec::new();
    match key.code {
        KeyCode::Up => flags.push("upArrow"),
        KeyCode::Down => flags.push("downArrow"),
        KeyCode::Left => flags.push("leftArrow"),
        KeyCode::Right => flags.push("rightArrow"),
        KeyCode::PageDown => flags.push("pageDown"),
        KeyCode::PageUp => flags.push("pageUp"),
        KeyCode::Home => flags.push("home"),
        KeyCode::End => flags.push("end"),
        KeyCode::Enter => flags.push("return"),
        KeyCode::Escape => flags.push("escape"),
        KeyCode::Tab => flags.push("tab"),
        KeyCode::Backspace => flags.push("backspace"),
        KeyCode::Delete => flags.push("delete"),
        _ => {}
    }
    if key.ctrl {
        flags.push("ctrl");
    }
    if key.shift {
        flags.push("shift");
    }
    if key.meta {
        flags.push("meta");
    }
    if key.super_key {
        flags.push("super");
    }
    if key.hyper {
        flags.push("hyper");
    }
    if key.caps_lock {
        flags.push("capsLock");
    }
    if key.num_lock {
        flags.push("numLock");
    }
    let phase = match key.event_type {
        Some(KeyKind::Press) => "@press",
        Some(KeyKind::Repeat) => "@repeat",
        Some(KeyKind::Release) => "@release",
        None => "",
    };
    format!("{}:{}{}", json_string(key.input()), flags.join("+"), phase)
}

#[derive(Clone, Default)]
struct Log(Rc<RefCell<Vec<String>>>);

impl Log {
    fn push(&self, entry: impl Into<String>) {
        self.0.borrow_mut().push(entry.into());
    }

    fn take(&self) -> Vec<String> {
        self.0.take()
    }
}

#[derive(Clone, PartialEq)]
struct LifecycleState {
    parent_default: bool,
    parent_active: bool,
    child_active: bool,
    input_active: bool,
    show_late: bool,
    ver: u8,
}

impl Default for LifecycleState {
    fn default() -> Self {
        Self {
            parent_default: false,
            parent_active: false,
            child_active: false,
            input_active: false,
            show_late: false,
            ver: 1,
        }
    }
}

#[component]
fn Child(active: bool, version: u8) -> Element {
    let log = use_context::<Log>();
    use_paste(InputOptions::default().active(active), move |text| {
        log.push(format!("child@{version}:{text}"));
    });
    rsx! {}
}

#[component]
fn Late() -> Element {
    let log = use_context::<Log>();
    use_paste(InputOptions::default(), move |text| {
        log.push(format!("late:{text}"));
    });
    rsx! {}
}

fn lifecycle_app() -> Element {
    let state = use_context::<Signal<LifecycleState>>();
    let log = use_context::<Log>();
    let current = state();
    let parent_log = log.clone();
    let parent_opts = if current.parent_default {
        InputOptions::default()
    } else {
        InputOptions::default().active(current.parent_active)
    };
    use_paste(parent_opts, move |text| {
        parent_log.push(format!("parent@{}:{text}", current.ver));
    });
    use_input_with_text(current.input_active, move |input, _| {
        log.push(format!("in:{}", json_string(input)));
    });
    rsx! {
        Child { active: current.child_active, version: current.ver }
        if current.show_late {
            Late {}
        }
        text { "ok" }
    }
}

fn run_lifecycle() -> io::Result<String> {
    let queue = ChunkQueue::default();
    let log = Log::default();
    let raw = Rc::new(RefCell::new(Vec::<&'static str>::new()));
    let capture = PasteModeCapture::default();
    let transitions = raw.clone();
    let stream = InputStream::with_raw_mode(queue.clone(), move |enabled| {
        transitions
            .borrow_mut()
            .push(if enabled { "on" } else { "off" });
        Ok(())
    });
    let dom = VirtualDom::new(lifecycle_app);
    dom.provide_root_context(log.clone());
    let mut state = dom.in_scope(ScopeId::ROOT, || {
        Signal::new_in_scope(LifecycleState::default(), ScopeId::ROOT)
    });
    dom.provide_root_context(state);
    let options = Options {
        columns: 20,
        rows: 10,
        interactive: true,
        stdout_is_tty: true,
        screen_reader: false,
        ..Default::default()
    };
    let mut renderer =
        Renderer::mount_with_streams(dom, capture.clone(), stream, io::sink(), options)?;

    let mut trace = Vec::new();
    let record = |label: &str, trace: &mut Vec<String>| {
        trace.push(format!(
            "{label}:{}[{}][{}]",
            log.take().join(","),
            raw.borrow().join(","),
            capture.summary()
        ));
    };

    record("mount", &mut trace);

    let steps: [(&str, Option<&str>, fn(&mut LifecycleState)); 6] = [
        ("first-on", Some("one"), |s| s.parent_default = true),
        ("second-on", Some("two"), |s| s.child_active = true),
        ("replace", Some("three"), |s| s.ver = 2),
        ("child-off", Some("four"), |s| {
            s.child_active = false;
            s.input_active = true;
        }),
        ("last-off", Some("five"), |s| {
            s.parent_default = false;
            s.parent_active = false;
        }),
        ("reactivate", Some("six"), |s| s.child_active = true),
    ];

    for (label, payload, edit) in steps {
        let mut next = state.peek().clone();
        edit(&mut next);
        state.set(next);
        renderer.render()?;
        if let Some(payload) = payload {
            let _ = log.take();
            queue.push(&format!("\x1b[200~{payload}\x1b[201~"));
            renderer.read_input()?;
            renderer.render()?;
        }
        record(label, &mut trace);
    }

    renderer.suspend(|| {
        record("suspended", &mut trace);
    })?;
    let _ = log.take();
    queue.push("\x1b[200~seven\x1b[201~");
    renderer.read_input()?;
    renderer.render()?;
    record("resumed", &mut trace);

    for (label, payload, edit) in [
        (
            "all-off",
            None,
            (|s: &mut LifecycleState| {
                s.child_active = false;
                s.input_active = false;
            }) as fn(&mut LifecycleState),
        ),
        ("late-on", Some("eight"), |s| s.show_late = true),
        ("late-off", None, |s| s.show_late = false),
        ("pre-unmount", None, |s| s.show_late = true),
    ] {
        let mut next = state.peek().clone();
        edit(&mut next);
        state.set(next);
        renderer.render()?;
        if let Some(payload) = payload {
            let _ = log.take();
            queue.push(&format!("\x1b[200~{payload}\x1b[201~"));
            renderer.read_input()?;
            renderer.render()?;
        }
        record(label, &mut trace);
    }

    renderer.unmount()?;
    record("end", &mut trace);
    Ok(trace.join("|"))
}

fn matrix_app() -> Element {
    use_paste(InputOptions::default(), |_| {});
    rsx! { text { "ok" } }
}

fn run_matrix() -> io::Result<String> {
    let mut entries = Vec::new();
    for (label, stdout_is_tty, interactive) in [
        ("tty-on", true, true),
        ("tty-off", true, false),
        ("pipe-on", false, true),
        ("pipe-off", false, false),
    ] {
        let raw = Rc::new(RefCell::new(Vec::<&'static str>::new()));
        let capture = PasteModeCapture::default();
        let transitions = raw.clone();
        let stream = InputStream::with_raw_mode(io::empty(), move |enabled| {
            transitions
                .borrow_mut()
                .push(if enabled { "on" } else { "off" });
            Ok(())
        });
        let options = Options {
            columns: 20,
            rows: 10,
            interactive,
            stdout_is_tty,
            screen_reader: false,
            ..Default::default()
        };
        let mut renderer = Renderer::mount_with_streams(
            VirtualDom::new(matrix_app),
            capture.clone(),
            stream,
            io::sink(),
            options,
        )?;
        let snap = || format!("[{}][{}]", raw.borrow().join(","), capture.summary());
        let before = snap();
        let mut during = String::new();
        renderer.suspend(|| {
            during = snap();
        })?;
        let after = snap();
        renderer.unmount()?;
        let end = snap();
        entries.push(format!("{label}:b={before},s={during},r={after},e={end}"));
    }
    Ok(entries.join("|"))
}

fn fragment_listener() -> Element {
    let log = use_context::<Log>();
    let paste_log = log.clone();
    use_input(InputOptions::default(), move |key| {
        log.push(format!("in:{}", format_key(&key)));
    });
    use_paste(InputOptions::default(), move |text| {
        paste_log.push(format!("paste:{}", json_string(&text)));
    });
    rsx! {}
}

fn toggle_fragment_listener() -> Element {
    let active = use_context::<Signal<bool>>();
    let log = use_context::<Log>();
    let paste_log = log.clone();
    use_input(InputOptions::default(), move |key| {
        log.push(format!("in:{}", format_key(&key)));
    });
    use_paste(active(), move |text| {
        paste_log.push(format!("paste:{}", json_string(&text)));
    });
    rsx! {}
}

fn paste_only_listener() -> Element {
    let active = use_context::<Signal<bool>>();
    let log = use_context::<Log>();
    use_paste(active(), move |text| {
        log.push(format!("paste:{}", json_string(&text)));
    });
    rsx! {}
}

fn run_fragments() -> io::Result<String> {
    let mut parts = Vec::new();

    {
        let queue = ChunkQueue::default();
        let log = Log::default();
        let dom = VirtualDom::new(fragment_listener);
        dom.provide_root_context(log.clone());
        let mut renderer = Renderer::mount_with_streams(
            dom,
            io::sink(),
            InputStream::with_raw_mode(queue.clone(), |_| Ok(())),
            io::sink(),
            Options {
                exit_on_ctrl_c: true,
                ..Default::default()
            },
        )?;
        let mut send = |chunk: &str| -> io::Result<()> {
            queue.push(chunk);
            renderer.read_input()?;
            Ok(())
        };

        let payload = "line1\r\n\t\x03\x1b[A\x1b[?1u\x1b[200~nested\x1b[201x\x7f\x08\x1b";
        let wire = format!("\x1b[200~{payload}\x1b[201~");
        for ch in wire.chars() {
            let mut buf = [0u8; 4];
            send(ch.encode_utf8(&mut buf))?;
        }

        for piece in ["\x1b[200", "~", "é", "界", "\x1b[201", "~"] {
            send(piece)?;
        }

        let start = "\x1b[200~";
        let end = "\x1b[201~";
        for cut in 1..start.len() {
            send(&start[..cut])?;
            send(&format!("{}p\x03q{}", &start[cut..], &end[..cut]))?;
            send(&end[cut..])?;
        }

        send("pre\x1b[200~mid\x03\x1b[201~post")?;
        send("\x1b[200~first\x1b[201~\x1b[200~second\x1b[201~")?;
        send("\x1b[200~\x1b[201~")?;
        renderer.unmount()?;
        parts.push(log.take().join("|"));
    }

    {
        let queue = ChunkQueue::default();
        let clock = Rc::new(Cell::new(Duration::ZERO));
        let now = clock.clone();
        let log = Log::default();
        let dom = VirtualDom::new(fragment_listener);
        dom.provide_root_context(log.clone());
        let options = dioxus_tui::runtime::FrameOptions::from(Options {
            exit_on_ctrl_c: true,
            ..Default::default()
        })
        .with_clock(move || now.get());
        let mut renderer = Renderer::mount_with_streams(
            dom,
            io::sink(),
            InputStream::with_raw_mode(queue.clone(), |_| Ok(())),
            io::sink(),
            options,
        )?;
        let send = |renderer: &mut Renderer<io::Sink>, chunk: &str| -> io::Result<()> {
            queue.push(chunk);
            renderer.read_input()?;
            Ok(())
        };
        let advance = |renderer: &mut Renderer<io::Sink>, ms: u64| -> io::Result<()> {
            let t = Duration::from_millis(ms);
            clock.set(t);
            renderer.tick(t)
        };

        send(&mut renderer, "\x1b[200")?;
        advance(&mut renderer, 50)?;
        log.push("@50");
        send(&mut renderer, "~ok\x1b[201~")?;

        send(&mut renderer, "\x1b[200~part1")?;
        advance(&mut renderer, 100)?;
        log.push("@100");
        send(&mut renderer, "\x1b[201")?;
        advance(&mut renderer, 150)?;
        log.push("@150");
        send(&mut renderer, "~")?;

        renderer.unmount()?;
        parts.push(log.take().join("|"));
    }

    {
        let queue = ChunkQueue::default();
        let log = Log::default();
        let dom = VirtualDom::new(toggle_fragment_listener);
        dom.provide_root_context(log.clone());
        let mut active = dom.in_scope(ScopeId::ROOT, || Signal::new_in_scope(true, ScopeId::ROOT));
        dom.provide_root_context(active);
        let mut renderer = Renderer::mount_with_streams(
            dom,
            io::sink(),
            InputStream::with_raw_mode(queue.clone(), |_| Ok(())),
            io::sink(),
            Options {
                exit_on_ctrl_c: true,
                ..Default::default()
            },
        )?;
        queue.push("\x1b[200~half");
        renderer.read_input()?;
        active.set(false);
        renderer.render()?;
        queue.push("-done\x1b[201~");
        renderer.read_input()?;
        renderer.unmount()?;
        parts.push(log.take().join("|"));
    }

    {
        let queue = ChunkQueue::default();
        let log = Log::default();
        let dom = VirtualDom::new(paste_only_listener);
        dom.provide_root_context(log.clone());
        let mut active = dom.in_scope(ScopeId::ROOT, || Signal::new_in_scope(true, ScopeId::ROOT));
        dom.provide_root_context(active);
        let mut renderer = Renderer::mount_with_streams(
            dom,
            io::sink(),
            InputStream::with_raw_mode(queue.clone(), |_| Ok(())),
            io::sink(),
            Options::default(),
        )?;
        queue.push("\x1b[200~stale");
        renderer.read_input()?;
        active.set(false);
        renderer.render()?;
        active.set(true);
        renderer.render()?;
        queue.push("\x1b[200~fresh\x1b[201~");
        renderer.read_input()?;
        renderer.unmount()?;
        parts.push(log.take().join("|"));
    }

    Ok(parts.join("\n"))
}

fn fallback_focus_app() -> Element {
    let log = use_context::<Log>();
    let _ = use_focus(FocusOptions::default().id("f1").auto_focus(true));
    let _ = use_focus(FocusOptions::default().id("f2"));
    let paste_log = log.clone();
    use_paste(false, move |_| paste_log.push("unexpected-paste"));
    use_input(InputOptions::default(), move |key| {
        log.push(format!("in({})", format_key(&key)));
    });
    rsx! {}
}

fn fallback_ctrl_c_app() -> Element {
    let log = use_context::<Log>();
    use_input(InputOptions::default(), move |key| {
        log.push(format_key(&key));
    });
    rsx! {}
}

fn run_fallback() -> io::Result<String> {
    let mut sections = Vec::new();

    {
        let queue = ChunkQueue::default();
        let log = Log::default();
        let dom = VirtualDom::new(fallback_focus_app);
        dom.provide_root_context(log.clone());
        let mut renderer = Renderer::mount_with_streams(
            dom,
            io::sink(),
            InputStream::with_raw_mode(queue.clone(), |_| Ok(())),
            io::sink(),
            Options {
                exit_on_ctrl_c: false,
                ..Default::default()
            },
        )?;
        let manager = renderer
            .dom
            .in_scope(ScopeId::ROOT, consume_context::<FocusManager>);
        let active_focus = || manager.focused_id().unwrap_or_else(|| "-".into());
        log.push(format!("focus={}", active_focus()));
        for payload in [
            "hello\nworld",
            "",
            "\x03",
            "a\x03b",
            "\x1b[A",
            "\t",
            "\x1b",
            "\r",
            "A",
            "\x1b[97;5:2u",
            "\x1b[?0u",
        ] {
            queue.push(&format!("\x1b[200~{payload}\x1b[201~"));
            renderer.read_input()?;
            renderer.render()?;
            log.push(format!("focus={}", active_focus()));
        }
        renderer.unmount()?;
        sections.push(log.take().join("|"));
    }

    for payload in ["\x03", "a\x03b"] {
        let queue = ChunkQueue::default();
        let log = Log::default();
        let dom = VirtualDom::new(fallback_ctrl_c_app);
        dom.provide_root_context(log.clone());
        let mut renderer = Renderer::mount_with_streams(
            dom,
            io::sink(),
            InputStream::with_raw_mode(queue.clone(), |_| Ok(())),
            io::sink(),
            Options {
                exit_on_ctrl_c: true,
                ..Default::default()
            },
        )?;
        queue.push(&format!("\x1b[200~{payload}\x1b[201~"));
        renderer.read_input()?;
        queue.push("after");
        renderer.read_input()?;
        renderer.unmount()?;
        sections.push(log.take().join("|"));
    }

    Ok(sections.join("\n"))
}

fn replay() -> io::Result<String> {
    Ok(format!(
        "{}\n{}\n{}\n{}\n",
        run_lifecycle()?,
        run_matrix()?,
        run_fragments()?,
        run_fallback()?,
    ))
}

pub(super) fn run() -> io::Result<()> {
    io::stdout().write_all(replay()?.as_bytes())
}

// [spec:dtui:req:ink.input.paste/test]
#[test]
fn paste_lifecycle_fragments_and_fallback_match_ink() -> Result<(), String> {
    #[derive(Clone, Copy)]
    enum Suite {
        Lifecycle,
        Matrix,
        Fragments,
        Fallback,
    }

    struct Trace {
        suite: Suite,
        output: String,
    }

    fn capture(suite: Suite) -> Trace {
        let output = match suite {
            Suite::Lifecycle => run_lifecycle().unwrap(),
            Suite::Matrix => run_matrix().unwrap(),
            Suite::Fragments => run_fragments().unwrap(),
            Suite::Fallback => run_fallback().unwrap(),
        };
        Trace { suite, output }
    }

    fn verify(Trace { suite, output }: Trace) -> Result<(), String> {
        let (label, expected) = match suite {
            Suite::Lifecycle => (
                "lifecycle",
                concat!(
                    "mount:[][]|",
                    "first-on:parent@1:one[on][on]|",
                    "second-on:parent@1:two,child@1:two[on][on]|",
                    "replace:parent@2:three,child@2:three[on][on]|",
                    "child-off:parent@2:four[on][on]|",
                    "last-off:in:\"five\"[on][on,off]|",
                    "reactivate:child@2:six[on][on,off,on]|",
                    "suspended:[on,off][on,off,on,off]|",
                    "resumed:child@2:seven[on,off,on][on,off,on,off,on]|",
                    "all-off:[on,off,on,off][on,off,on,off,on,off]|",
                    "late-on:late:eight[on,off,on,off,on][on,off,on,off,on,off,on]|",
                    "late-off:[on,off,on,off,on,off][on,off,on,off,on,off,on,off]|",
                    "pre-unmount:[on,off,on,off,on,off,on][on,off,on,off,on,off,on,off,on]|",
                    "end:[on,off,on,off,on,off,on,off][on,off,on,off,on,off,on,off,on,off]",
                ),
            ),
            Suite::Matrix => (
                "matrix",
                concat!(
                    "tty-on:b=[on][on],s=[on,off][on,off],r=[on,off,on][on,off,on],e=[on,off,on,off][on,off,on,off]|",
                    "tty-off:b=[on][on],s=[on][on],r=[on][on],e=[on,off][on,off]|",
                    "pipe-on:b=[on][],s=[on,off][],r=[on,off,on][],e=[on,off,on,off][]|",
                    "pipe-off:b=[on][],s=[on][],r=[on][],e=[on,off][]",
                ),
            ),
            Suite::Fragments => (
                "fragments",
                concat!(
                    "paste:\"line1\\r\\n\\t\\u0003\\u001b[A\\u001b[?1u\\u001b[200~nested\\u001b[201x\x7f\\b\\u001b\"|",
                    "paste:\"é界\"|",
                    "paste:\"p\\u0003q\"|paste:\"p\\u0003q\"|paste:\"p\\u0003q\"|paste:\"p\\u0003q\"|paste:\"p\\u0003q\"|",
                    "in:\"pre\":|paste:\"mid\\u0003\"|in:\"post\":|",
                    "paste:\"first\"|paste:\"second\"|paste:\"\"\n",
                    "@50|paste:\"ok\"|@100|@150|paste:\"part1\"\n",
                    "in:\"half-done\":\n",
                    "paste:\"fresh\"",
                ),
            ),
            Suite::Fallback => (
                "fallback",
                concat!(
                    "focus=f1|",
                    "in(\"hello\\nworld\":)|focus=f1|",
                    "in(\"\":)|focus=f1|",
                    "in(\"c\":ctrl)|focus=f1|",
                    "in(\"a\\u0003b\":)|focus=f1|",
                    "in(\"\":upArrow)|focus=f1|",
                    "in(\"\":tab)|focus=f2|",
                    "in(\"\":escape)|focus=-|",
                    "in(\"\\r\":return)|focus=-|",
                    "in(\"A\":shift)|focus=-|",
                    "in(\"a\":ctrl@repeat)|focus=-|",
                    "in(\"[?0u\":)|focus=-\n",
                    "\n",
                    "\"a\\u0003b\":|\"after\":",
                ),
            ),
        };
        if output != expected {
            return Err(format!(
                "{label} mismatch:\n  got:  {output:?}\n  want: {expected:?}"
            ));
        }
        Ok(())
    }

    for suite in [
        Suite::Lifecycle,
        Suite::Matrix,
        Suite::Fragments,
        Suite::Fallback,
    ] {
        verify(capture(suite))?;
    }
    Ok(())
}
