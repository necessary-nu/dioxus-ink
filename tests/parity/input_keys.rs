use dioxus_ink::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    io::{self, Read, Write},
    rc::Rc,
    time::Duration,
};

#[derive(Clone, Default)]
pub(super) struct ChunkQueue(Rc<RefCell<VecDeque<Vec<u8>>>>);

impl ChunkQueue {
    pub(super) fn push(&self, chunk: &str) {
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

fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn event_type_name(event_type: Option<KeyKind>) -> &'static str {
    match event_type {
        Some(KeyKind::Press) => "press",
        Some(KeyKind::Repeat) => "repeat",
        Some(KeyKind::Release) => "release",
        None => "none",
    }
}

pub(super) fn format_key_event(input: &str, key: &Key) -> String {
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
    format!(
        "{}:{}:{}",
        json_string(input),
        flags.join("+"),
        event_type_name(key.event_type)
    )
}

fn format_event(tag: &str, input: &str, key: &Key) -> String {
    format!("{tag}:{}", format_key_event(input, key))
}

#[derive(Clone, Default)]
struct Trace(Rc<RefCell<Vec<String>>>);

impl Trace {
    fn push(&self, entry: impl Into<String>) {
        self.0.borrow_mut().push(entry.into());
    }
}

fn listener() -> Element {
    let trace = use_context::<Trace>();
    let mut stage = use_signal(|| 0u8);
    let current = stage();
    let primary = trace.clone();
    let peer = trace.clone();
    use_input_with_text(true, move |input, key| {
        assert_eq!(input, key.input());
        let tag = match current {
            0 => "h1",
            1 => "h2",
            _ => "h3",
        };
        primary.push(format_event(tag, input, &key));
        if current == 0 && input == "!" {
            stage.set(1);
        } else if current == 1 && input == "@" {
            stage.set(2);
        }
    });
    use_input_with_text(true, move |input, key| {
        if matches!(input, "!" | "@" | "check") {
            peer.push(format!(
                "peer:{}:{}",
                json_string(input),
                event_type_name(key.event_type)
            ));
        }
    });
    rsx! {}
}

struct Session {
    renderer: Renderer<io::Sink>,
    queue: ChunkQueue,
    clock: Rc<Cell<Duration>>,
    now_ms: u64,
    trace: Trace,
}

impl Session {
    fn start() -> io::Result<Self> {
        let queue = ChunkQueue::default();
        let clock = Rc::new(Cell::new(Duration::ZERO));
        let now = clock.clone();
        let trace = Trace::default();
        let dom = VirtualDom::new(listener);
        dom.provide_root_context(trace.clone());
        let options = dioxus_ink::runtime::FrameOptions::from(Options {
            exit_on_ctrl_c: false,
            ..Default::default()
        })
        .with_clock(move || now.get());
        let renderer = Renderer::mount_with_streams(
            dom,
            io::sink(),
            InputStream::from(queue.clone()),
            io::sink(),
            options,
        )?;
        Ok(Self {
            renderer,
            queue,
            clock,
            now_ms: 0,
            trace,
        })
    }

    fn send(&mut self, chunk: &str) -> io::Result<()> {
        self.queue.push(chunk);
        self.renderer.read_input()?;
        self.renderer.render()?;
        Ok(())
    }

    fn send_flushed(&mut self, chunk: &str) -> io::Result<()> {
        self.queue.push(chunk);
        self.renderer.read_input()?;
        self.now_ms += 20;
        let time = Duration::from_millis(self.now_ms);
        self.clock.set(time);
        self.renderer.tick(time)?;
        self.renderer.render()?;
        Ok(())
    }

    fn finish(self) -> io::Result<String> {
        self.renderer.unmount()?;
        Ok(self.trace.0.take().join("|"))
    }
}

fn replay() -> io::Result<String> {
    let mut sections = Vec::new();

    {
        let mut session = Session::start()?;
        for seq in [
            "hello",
            "!",
            "check",
            "@",
            "check",
            "a",
            "hello",
            "é界",
            "a\rb\tc\nd",
            " ",
            "\r",
            "\n",
            "\x1bOM",
            "\x1b\r",
            "\x1b[97;1;97:98u",
            "\x1b[13;1;10u",
            "\x1b[9;1;9u",
            "\x1b[57414u",
        ] {
            session.send(seq)?;
        }
        sections.push(session.finish()?);
    }

    {
        let mut session = Session::start()?;
        session.send("!")?;
        session.send("@")?;
        for seq in [
            "\x1b[A",
            "\x1b[B",
            "\x1b[C",
            "\x1b[D",
            "\x1bOA",
            "\x1bOB",
            "\x1bOC",
            "\x1bOD",
            "\x1b[1;5A",
            "\x1b[1;2:2B",
            "\x1b[1;3:3C",
            "\x1b[1;1:1D",
            "\x1b[57419u",
            "\x1b[57420u",
            "\x1b[57417u",
            "\x1b[57418u",
            "\x1b[5~",
            "\x1b[6~",
            "\x1b[[5~",
            "\x1b[[6~",
            "\x1b[5;1:2~",
            "\x1b[6;1:3~",
            "\x1b[57421u",
            "\x1b[57422u",
            "\x1b[H",
            "\x1b[F",
            "\x1b[1~",
            "\x1b[4~",
            "\x1b[7~",
            "\x1b[8~",
            "\x1bOH",
            "\x1bOF",
            "\x1b[1;1:2H",
            "\x1b[1;1:3F",
            "\x1b[57423u",
            "\x1b[57424u",
        ] {
            session.send(seq)?;
        }
        sections.push(session.finish()?);
    }

    {
        let mut session = Session::start()?;
        session.send("!")?;
        session.send("@")?;
        session.send_flushed("\x1b")?;
        session.send_flushed("\x1b\x1b")?;
        for seq in [
            "\x1b[27u",
            "\x1b[27;3u",
            "\x1b[27;1:3u",
            "\x7f",
            "\x08",
            "\x1b\x7f",
            "\x1b\x08",
            "\x1b[127u",
            "\x1b[127;1:2u",
            "\x1b[127;1:3u",
            "\x1b[3~",
            "\x1b[3;1:2~",
            "\x1b[3;1:3~",
            "\x1b[3$",
            "\x1b[3^",
            "\x1b[57426u",
        ] {
            session.send(seq)?;
        }
        sections.push(session.finish()?);
    }

    {
        let mut session = Session::start()?;
        session.send("!")?;
        session.send("@")?;
        for seq in [
            "\x00",
            "\x1b\x00",
            "\x1b[32;5u",
            "\x01",
            "\x03",
            "\x1a",
            "\x1b\x01",
            "\x1b\n",
            "\x1c",
            "\x1d",
            "\x1e",
            "\x1f",
            "\x1b[97;5u",
            "\x1b[97;5:2u",
            "\x1b[97;5:3u",
            "\x1b[97;6u",
        ] {
            session.send(seq)?;
        }
        sections.push(session.finish()?);
    }

    {
        let mut session = Session::start()?;
        session.send("!")?;
        session.send("@")?;
        for seq in [
            "A",
            "Z",
            "\x1bA",
            "a",
            "AB",
            "É",
            "\x1bÉ",
            "\x1b[65u",
            "\x1b[65;2u",
            "\x1b[Z",
            "\x1b[a",
        ] {
            session.send(seq)?;
        }
        sections.push(session.finish()?);
    }

    {
        let mut session = Session::start()?;
        session.send("!")?;
        session.send("@")?;
        for seq in [
            "\x1bOP",
            "\x1b[15~",
            "\x1b[1;5R",
            "\x1b[[A",
            "\x1b[2~",
            "\x1b[2$",
            "\x1b[E",
            "\x1b[57427~",
            "\x1b[57376u",
            "\x1b[57358u",
            "\x1b[57428u",
            "\x1b[57441u",
            "\x1b[57399u",
            "\x1b[9999999u",
        ] {
            session.send(seq)?;
        }
        sections.push(session.finish()?);
    }

    Ok(format!("{}\n", sections.join("\n")))
}

pub(super) fn run() -> io::Result<()> {
    io::stdout().write_all(replay()?.as_bytes())
}

#[cfg(test)]
struct Transcript {
    handler_and_text: String,
    arrows_and_navigation: String,
    escape_and_deletion: String,
    control_keys: String,
    uppercase_shift_inference: String,
    functional_keys: String,
}

// [spec:dtui:req:ink.input.keys/test]
#[test]
fn input_handlers_receive_logical_text_and_key_phases() -> Result<(), String> {
    fn capture() -> Transcript {
        let output = replay().unwrap();
        let mut lines = output.lines();
        Transcript {
            handler_and_text: lines.next().unwrap().to_owned(),
            arrows_and_navigation: lines.next().unwrap().to_owned(),
            escape_and_deletion: lines.next().unwrap().to_owned(),
            control_keys: lines.next().unwrap().to_owned(),
            uppercase_shift_inference: lines.next().unwrap().to_owned(),
            functional_keys: lines.next().unwrap().to_owned(),
        }
    }

    fn verify(
        Transcript {
            handler_and_text,
            arrows_and_navigation,
            escape_and_deletion,
            control_keys,
            uppercase_shift_inference,
            functional_keys,
        }: Transcript,
    ) -> Result<(), String> {
        let expected = [
            (
                "handler-and-text",
                handler_and_text.as_str(),
                concat!(
                    "h1:\"hello\"::none|",
                    "h1:\"!\"::none|peer:\"!\":none|",
                    "h2:\"check\"::none|peer:\"check\":none|",
                    "h2:\"@\"::none|peer:\"@\":none|",
                    "h3:\"check\"::none|peer:\"check\":none|",
                    "h3:\"a\"::none|h3:\"hello\"::none|h3:\"é界\"::none|h3:\"a\\rb\\tc\\nd\"::none|",
                    "h3:\" \"::none|h3:\"\\r\":return:none|h3:\"\\n\"::none|",
                    "h3:\"\\r\":return:none|h3:\"\\r\":return+meta:none|",
                    "h3:\"ab\"::press|h3:\"\\n\":return:press|h3:\"\\t\":tab:press|h3:\"\\r\":return:press",
                ),
            ),
            (
                "arrows-and-navigation",
                arrows_and_navigation.as_str(),
                concat!(
                    "h1:\"!\"::none|peer:\"!\":none|h2:\"@\"::none|peer:\"@\":none|",
                    "h3:\"\":upArrow:none|h3:\"\":downArrow:none|h3:\"\":rightArrow:none|h3:\"\":leftArrow:none|",
                    "h3:\"\":upArrow:none|h3:\"\":downArrow:none|h3:\"\":rightArrow:none|h3:\"\":leftArrow:none|",
                    "h3:\"\":upArrow+ctrl:press|h3:\"\":downArrow+shift:repeat|h3:\"\":rightArrow+meta:release|h3:\"\":leftArrow:press|",
                    "h3:\"\":upArrow:press|h3:\"\":downArrow:press|h3:\"\":leftArrow:press|h3:\"\":rightArrow:press|",
                    "h3:\"\":pageUp:press|h3:\"\":pageDown:press|h3:\"\":pageUp:none|h3:\"\":pageDown:none|",
                    "h3:\"\":pageUp:repeat|h3:\"\":pageDown:release|h3:\"\":pageUp:press|h3:\"\":pageDown:press|",
                    "h3:\"\":home:none|h3:\"\":end:none|h3:\"\":home:none|h3:\"\":end:none|",
                    "h3:\"\":home:press|h3:\"\":end:press|h3:\"\":home:none|h3:\"\":end:none|",
                    "h3:\"\":home:repeat|h3:\"\":end:release|h3:\"\":home:press|h3:\"\":end:press",
                ),
            ),
            (
                "escape-and-deletion",
                escape_and_deletion.as_str(),
                concat!(
                    "h1:\"!\"::none|peer:\"!\":none|h2:\"@\"::none|peer:\"@\":none|",
                    "h3:\"\":escape:none|h3:\"\\u001b\":escape+meta:none|",
                    "h3:\"\":escape:press|h3:\"\":escape+meta:press|h3:\"\":escape:release|",
                    "h3:\"\":backspace:none|h3:\"\":backspace:none|h3:\"\":backspace+meta:none|h3:\"\":backspace+meta:none|",
                    "h3:\"\":backspace:press|h3:\"\":backspace:repeat|h3:\"\":backspace:release|",
                    "h3:\"\":delete:press|h3:\"\":delete:repeat|h3:\"\":delete:release|",
                    "h3:\"\":delete+shift:none|h3:\"\":delete+ctrl:none|h3:\"\":delete:press",
                ),
            ),
            (
                "control-keys",
                control_keys.as_str(),
                concat!(
                    "h1:\"!\"::none|peer:\"!\":none|h2:\"@\"::none|peer:\"@\":none|",
                    "h3:\" \":ctrl:none|h3:\" \":ctrl+meta:none|h3:\" \":ctrl:press|",
                    "h3:\"a\":ctrl:none|h3:\"c\":ctrl:none|h3:\"z\":ctrl:none|h3:\"a\":ctrl+meta:none|",
                    "h3:\"j\":ctrl+meta:none|h3:\"\\\\\":ctrl:none|h3:\"]\":ctrl:none|h3:\"^\":ctrl:none|h3:\"_\":ctrl:none|",
                    "h3:\"a\":ctrl:press|h3:\"a\":ctrl:repeat|h3:\"a\":ctrl:release|h3:\"a\":ctrl+shift:press",
                ),
            ),
            (
                "uppercase-shift-inference",
                uppercase_shift_inference.as_str(),
                concat!(
                    "h1:\"!\"::none|peer:\"!\":none|h2:\"@\"::none|peer:\"@\":none|",
                    "h3:\"A\":shift:none|h3:\"Z\":shift:none|h3:\"A\":shift+meta:none|",
                    "h3:\"a\"::none|h3:\"AB\"::none|h3:\"É\"::none|h3:\"É\":meta:none|",
                    "h3:\"A\"::press|h3:\"A\":shift:press|",
                    "h3:\"\":tab+shift:none|h3:\"\":upArrow+shift:none",
                ),
            ),
            (
                "functional-keys",
                functional_keys.as_str(),
                concat!(
                    "h1:\"!\"::none|peer:\"!\":none|h2:\"@\"::none|peer:\"@\":none|",
                    "h3:\"\"::none|h3:\"\"::press|h3:\"\":ctrl:none|h3:\"\"::none|",
                    "h3:\"\"::press|h3:\"\":shift:none|h3:\"\"::none|h3:\"\"::press|",
                    "h3:\"\"::press|h3:\"\"::press|h3:\"\"::press|h3:\"\"::press|h3:\"\"::press|h3:\"\"::none",
                ),
            ),
        ];

        for (label, got, want) in expected {
            if got != want {
                return Err(format!("{label} mismatch:\n  got:  {got}\n  want: {want}"));
            }
        }
        Ok(())
    }

    let observed = capture();
    verify(observed)
}
