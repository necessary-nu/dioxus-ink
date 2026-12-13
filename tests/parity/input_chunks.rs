use dioxus_tui::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    io::{self, Read, Write},
    rc::Rc,
    time::Duration,
};

const SPLIT_SEQUENCES: &[&str] = &[
    "\x1b[A",
    "\x1b[1;5A",
    "\x1b[1;2B",
    "\x1b[1;3C",
    "\x1b[1;6D",
    "\x1b[1;9A",
    "\x1b[Z",
    "\x1b[1~",
    "\x1b[3~",
    "\x1b[4~",
    "\x1b[5~",
    "\x1b[6~",
    "\x1b[7~",
    "\x1b[8~",
    "\x1b[15;2~",
    "\x1b[1;5R",
    "\x1b[[A",
    "\x1b[[5~",
    "\x1b[a",
    "\x1b[2$",
    "\x1b[3^",
    "\x1bOA",
    "\x1bOM",
    "\x1bOP",
    "\x1bO2P",
    "\x1bO1;5P",
    "\x1bOa",
    "\x1b\x1b[A",
    "\x1b\x1b[1;5A",
    "\x1b\x1bOM",
    "\x1b\x1bOA",
    "\x1b\x1b[2$",
    "\x1ba",
    "\x1bA",
    "\x1b\r",
    "\x1b\x7f",
    "\x1b\n",
    "\x1b\x1ba",
    "\x1b[\x01",
];

const SPLIT_REPLIES: &[&str] = &["\x1b[?62;22c", "\x1b[?1u", "\x1b[12;34R", "\x1b[<0;10;20M"];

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

pub(super) fn json_string(text: &str) -> String {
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

fn format_key(key: &Key) -> String {
    let mut flags = Vec::new();
    let text = match &key.code {
        KeyCode::Up => {
            flags.push("upArrow");
            String::new()
        }
        KeyCode::Down => {
            flags.push("downArrow");
            String::new()
        }
        KeyCode::Left => {
            flags.push("leftArrow");
            String::new()
        }
        KeyCode::Right => {
            flags.push("rightArrow");
            String::new()
        }
        KeyCode::PageDown => {
            flags.push("pageDown");
            String::new()
        }
        KeyCode::PageUp => {
            flags.push("pageUp");
            String::new()
        }
        KeyCode::Home => {
            flags.push("home");
            String::new()
        }
        KeyCode::End => {
            flags.push("end");
            String::new()
        }
        KeyCode::Enter => {
            flags.push("return");
            "\r".to_owned()
        }
        KeyCode::Escape => {
            flags.push("escape");
            if key.meta {
                "\x1b".to_owned()
            } else {
                String::new()
            }
        }
        KeyCode::Tab => {
            flags.push("tab");
            String::new()
        }
        KeyCode::Backspace => {
            flags.push("backspace");
            String::new()
        }
        KeyCode::Delete => {
            flags.push("delete");
            String::new()
        }
        KeyCode::Insert | KeyCode::Function(_) | KeyCode::Clear | KeyCode::Null => String::new(),
        KeyCode::Char(ch) => ch.to_string(),
        KeyCode::Text(text) => text.clone(),
    };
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
    format!("{}:{}", json_string(&text), flags.join("+"))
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
    let paste = trace.clone();
    use_input(true, move |key| trace.push(format_key(&key)));
    use_paste(true, move |text| {
        paste.push(format!("paste:{}", json_string(&text)))
    });
    rsx! {}
}

struct Session {
    renderer: Renderer<io::Sink>,
    queue: ChunkQueue,
    clock: Rc<Cell<Duration>>,
    trace: Trace,
}

impl Session {
    fn start(exit_on_ctrl_c: bool) -> io::Result<Self> {
        let queue = ChunkQueue::default();
        let clock = Rc::new(Cell::new(Duration::ZERO));
        let now = clock.clone();
        let trace = Trace::default();
        let dom = VirtualDom::new(listener);
        dom.provide_root_context(trace.clone());
        let options = dioxus_tui::runtime::FrameOptions::from(Options {
            exit_on_ctrl_c,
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
            trace,
        })
    }

    fn send(&mut self, chunk: &str) -> io::Result<()> {
        self.queue.push(chunk);
        self.renderer.read_input()?;
        Ok(())
    }

    fn advance(&mut self, millis: u64) -> io::Result<()> {
        let time = Duration::from_millis(millis);
        self.clock.set(time);
        self.renderer.tick(time)
    }

    fn mark(&self, label: &str) {
        self.trace.push(label);
    }

    fn finish(self) -> io::Result<String> {
        self.renderer.unmount()?;
        Ok(self.trace.0.take().join("|"))
    }
}

fn replay() -> io::Result<String> {
    let mut sections = Vec::new();

    {
        let mut session = Session::start(false)?;
        for chunk in [
            "hello",
            "a\rb\tc\nd",
            "é界",
            "AB",
            "a\x7f\x7f\x08b\x03c",
            "\x7f\x08\x03",
            "\r",
            "\n",
            "\t",
            "\x00",
            "\x01",
        ] {
            session.send(chunk)?;
        }
        sections.push(session.finish()?);
    }

    {
        let mut session = Session::start(false)?;
        for &seq in SPLIT_SEQUENCES {
            session.send(seq)?;
            for cut in 1..seq.len() {
                session.send(&seq[..cut])?;
                session.send(&seq[cut..])?;
            }
            for ch in seq.chars() {
                let mut buf = [0u8; 4];
                session.send(ch.encode_utf8(&mut buf))?;
            }
        }
        sections.push(session.finish()?);
    }

    {
        let mut session = Session::start(false)?;
        session.send("\x1b")?;
        session.advance(19)?;
        session.mark("@19");
        session.advance(20)?;
        session.mark("@20");

        session.send("\x1b")?;
        session.advance(35)?;
        session.mark("@35");
        session.send("[1;")?;
        session.advance(54)?;
        session.mark("@54");
        session.send("5A")?;
        session.advance(80)?;
        session.mark("@80");

        session.send("\x1b[")?;
        session.advance(99)?;
        session.mark("@99");
        session.advance(100)?;
        session.mark("@100");

        session.send("\x1b[1;")?;
        session.advance(120)?;
        session.mark("@120");

        session.send("\x1bO")?;
        session.advance(140)?;
        session.mark("@140");

        session.send("\x1bO1;")?;
        session.advance(160)?;
        session.mark("@160");

        session.send("\x1b\x1b")?;
        session.advance(180)?;
        session.mark("@180");

        session.send("\x1b[20")?;
        session.advance(200)?;
        session.mark("@200");

        session.send("\x1b[200")?;
        session.advance(250)?;
        session.mark("@250");
        session.send("~hello\nworld\x1b[201~")?;
        session.mark("@250-end");
        sections.push(session.finish()?);
    }

    {
        let mut session = Session::start(false)?;
        session.send(concat!(
            "pre",
            "\x1b[?0u\x1b[?1u\x1b[?31u",
            "\x1b[?62;22c\x1b[>0;276;0c\x1b[12;34R",
            "\x1b[I\x1b[O\x1b[<0;10;20M\x1b[<0;10;20m",
            "\x1b[?2026;1$y\x1bOZ\x1bO1;5Z\x1b[999~",
            "post",
        ))?;
        for &reply in SPLIT_REPLIES {
            for cut in 1..reply.len() {
                session.send(&format!("<{}", &reply[..cut]))?;
                session.send(&format!("{}>", &reply[cut..]))?;
            }
        }
        sections.push(session.finish()?);
    }

    {
        let mut session = Session::start(true)?;
        session.send("ok\x03after")?;
        sections.push(session.finish()?);
    }

    Ok(format!("{}\n", sections.join("\n")))
}

pub(super) fn run() -> io::Result<()> {
    io::stdout().write_all(replay()?.as_bytes())
}

#[cfg(test)]
struct Transcript {
    runs: String,
    splits: Vec<String>,
    timeouts: String,
    replies: String,
    ctrl_c_exit: String,
}

// [spec:dtui:req:ink.input.chunks/test]
#[test]
fn chunks_preserve_runs_splits_timeouts_and_replies() -> Result<(), String> {
    fn capture() -> Transcript {
        let output = replay().unwrap();
        let mut lines = output.lines();
        Transcript {
            runs: lines.next().unwrap().to_owned(),
            splits: lines
                .next()
                .unwrap()
                .split('|')
                .map(str::to_owned)
                .collect(),
            timeouts: lines.next().unwrap().to_owned(),
            replies: lines.next().unwrap().to_owned(),
            ctrl_c_exit: lines.next().unwrap().to_owned(),
        }
    }

    fn verify(
        Transcript {
            runs,
            splits,
            timeouts,
            replies,
            ctrl_c_exit,
        }: Transcript,
    ) -> Result<(), String> {
        let expected_runs = concat!(
            "\"hello\":|\"a\\rb\\tc\\nd\":|\"é界\":|\"AB\":|\"a\":|",
            "\"\":backspace|\"\":backspace|\"\":backspace|\"b\":|\"c\":ctrl|\"c\":|",
            "\"\":backspace|\"\":backspace|\"c\":ctrl|",
            "\"\\r\":return|\"\\n\":|\"\":tab|\" \":ctrl|\"a\":ctrl",
        );
        let expected_timeouts = concat!(
            "@19|\"\":escape|@20|@35|@54|\"\":upArrow+ctrl|@80|@99|\"[\":|@100|",
            "\"[1;\":|@120|\"O\":shift+meta|@140|\"O1;\":|@160|",
            "\"\\u001b\":escape+meta|@180|\"[20\":|@200|@250|",
            "paste:\"hello\\nworld\"|@250-end",
        );
        let reply_pairs = "\"<\":|\">\":".repeat(SPLIT_REPLIES.iter().map(|r| r.len() - 1).sum());
        let expected_replies = format!(
            "\"pre\":|\"post\":|{}",
            reply_pairs
                .replace(":\"<\":", ":|\"<\":")
                .trim_end_matches('|')
        );

        for (label, got, want) in [
            ("runs", runs.as_str(), expected_runs),
            ("timeouts", timeouts.as_str(), expected_timeouts),
            ("replies", replies.as_str(), expected_replies.as_str()),
            ("ctrl_c_exit", ctrl_c_exit.as_str(), "\"ok\":"),
        ] {
            if got != want {
                return Err(format!("{label} mismatch:\n  got:  {got}\n  want: {want}"));
            }
        }

        let mut cursor = 0;
        for &seq in SPLIT_SEQUENCES {
            let count = if matches!(seq, "\x1b\x1ba" | "\x1b[\x01") {
                2
            } else {
                1
            };
            let whole = &splits[cursor..cursor + count];
            cursor += count;
            for _ in 0..seq.len() {
                let slice = &splits[cursor..cursor + count];
                if slice != whole {
                    return Err(format!("split {seq:?}: got {slice:?}, want {whole:?}"));
                }
                cursor += count;
            }
        }
        if cursor != splits.len() {
            return Err(format!(
                "consumed {cursor} of {} split events",
                splits.len()
            ));
        }
        Ok(())
    }

    let observed = capture();
    verify(observed)
}

#[test]
fn escape_flush_resets_on_suspend() -> io::Result<()> {
    let mut session = Session::start(false)?;
    assert_eq!(session.renderer.next_input_flush(), None);
    session.send("\x1b[")?;
    assert_eq!(
        session.renderer.next_input_flush(),
        Some(Duration::from_millis(20))
    );
    assert!(session.renderer.flush_pending_input()?);
    assert_eq!(session.renderer.next_input_flush(), None);
    assert!(!session.renderer.flush_pending_input()?);
    session.send("\x1b[1;")?;
    assert!(session.renderer.next_input_flush().is_some());
    session.renderer.suspend(|| ())?;
    assert_eq!(session.renderer.next_input_flush(), None);
    assert!(!session.renderer.flush_pending_input()?);
    assert_eq!(session.finish()?, "\"[\":");
    Ok(())
}
