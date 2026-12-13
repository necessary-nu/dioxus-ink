use dioxus_tui::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    env,
    io::{self, Read, Write},
    rc::Rc,
    time::Duration,
};

const STREAM_CASES: &[(&str, bool, bool, Option<bool>)] = &[
    ("tty-auto", true, true, None),
    ("pipe-both", false, false, None),
    ("pipe-in", false, true, None),
    ("pipe-out", true, false, None),
    ("tty-off", true, true, Some(false)),
    ("tty-on", true, true, Some(true)),
    ("pipe-out-on", true, false, Some(true)),
];

const MODE_CASES: &[(&str, Option<KittyKeyboardOptions>)] = &[
    ("omitted", None),
    (
        "disabled",
        Some(KittyKeyboardOptions {
            mode: KittyKeyboardMode::Disabled,
            flags: KittyFlags::DISAMBIGUATE_ESCAPE_CODES,
        }),
    ),
    (
        "default",
        Some(KittyKeyboardOptions {
            mode: KittyKeyboardMode::Auto,
            flags: KittyFlags::DISAMBIGUATE_ESCAPE_CODES,
        }),
    ),
    (
        "auto",
        Some(KittyKeyboardOptions {
            mode: KittyKeyboardMode::Auto,
            flags: KittyFlags::REPORT_EVENT_TYPES.union(KittyFlags::REPORT_ASSOCIATED_TEXT),
        }),
    ),
    (
        "enabled-default",
        Some(KittyKeyboardOptions {
            mode: KittyKeyboardMode::Enabled,
            flags: KittyFlags::DISAMBIGUATE_ESCAPE_CODES,
        }),
    ),
    (
        "enabled-flags",
        Some(KittyKeyboardOptions {
            mode: KittyKeyboardMode::Enabled,
            flags: KittyFlags::REPORT_EVENT_TYPES,
        }),
    ),
    (
        "enabled-empty",
        Some(KittyKeyboardOptions {
            mode: KittyKeyboardMode::Enabled,
            flags: KittyFlags::empty(),
        }),
    ),
];

#[derive(Clone, Default)]
struct Capture(Rc<RefCell<Vec<u8>>>);

impl Capture {
    fn take(&self) -> String {
        String::from_utf8(self.0.take()).unwrap()
    }
}

impl Write for Capture {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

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

fn extract_kitty(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut matches = Vec::new();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if bytes[i] == 0x1b && bytes[i + 1] == b'[' {
            if bytes[i + 2..].starts_with(b"?u") {
                matches.push("\x1b[?u".to_owned());
                i += 4;
                continue;
            }
            if bytes[i + 2..].starts_with(b"<u") {
                matches.push("\x1b[<u".to_owned());
                i += 4;
                continue;
            }
            if bytes[i + 2] == b'>' {
                let mut j = i + 3;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j > i + 3 && j < bytes.len() && bytes[j] == b'u' {
                    matches.push(text[i..=j].to_owned());
                    i = j + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    matches.join(",")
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

fn ready() -> Element {
    rsx! { text { "ready" } }
}

#[derive(Clone, Default)]
struct Keys(Rc<RefCell<Vec<String>>>);

fn panel() -> Element {
    let keys = use_context::<Keys>();
    use_input(true, move |key| match key.code {
        KeyCode::Char(ch) => keys.0.borrow_mut().push(ch.to_string()),
        KeyCode::Text(text) => keys.0.borrow_mut().push(text),
        _ => {}
    });
    rsx! { text { "ready" } }
}

fn run_matrix() -> io::Result<String> {
    let mut lines = Vec::new();
    for &(env_name, stdin_tty, stdout_tty, interactive) in STREAM_CASES {
        for &(mode_name, kitty) in MODE_CASES {
            let mut options = Options::for_output(stdout_tty);
            options.columns = 20;
            options.rows = 24;
            options.screen_reader = false;
            if let Some(flag) = interactive {
                options.interactive = flag;
            }
            if let Some(kitty) = kitty {
                options = options.with_kitty_keyboard(kitty);
            }
            let non_interactive = !options.interactive;
            let writer = Capture::default();
            let stdin = if stdin_tty {
                InputStream::with_raw_mode(io::empty(), |_| Ok(()))
            } else {
                InputStream::from(io::empty())
            };
            let renderer = Renderer::mount_with_streams(
                VirtualDom::new(ready),
                writer.clone(),
                stdin,
                io::sink(),
                options,
            )?;
            let mount_bytes = writer.take();
            renderer.unmount()?;
            let exit_bytes = writer.take();
            let mount_seq = extract_kitty(&mount_bytes);
            let exit_seq = extract_kitty(&exit_bytes);
            let raw = if non_interactive {
                format!(
                    "|raw={}|{}",
                    json_string(&mount_bytes),
                    json_string(&exit_bytes)
                )
            } else {
                String::new()
            };
            lines.push(format!(
                "{env_name}/{mode_name}:{mount_seq}|{exit_seq}{raw}"
            ));
        }
    }
    Ok(format!("{}\n", lines.join("\n")))
}

struct Session {
    renderer: Option<Renderer<Capture>>,
    writer: Capture,
    queue: ChunkQueue,
    clock: Rc<Cell<Duration>>,
    keys: Keys,
    steps: Vec<String>,
    raw_trace: String,
}

impl Session {
    fn start(kitty: KittyKeyboardOptions, interactive: bool) -> io::Result<Self> {
        let writer = Capture::default();
        let queue = ChunkQueue::default();
        let clock = Rc::new(Cell::new(Duration::ZERO));
        let now = clock.clone();
        let keys = Keys::default();
        let dom = VirtualDom::new(panel);
        dom.provide_root_context(keys.clone());
        let options = dioxus_tui::runtime::FrameOptions::from(
            Options {
                columns: 20,
                rows: 24,
                interactive,
                stdout_is_tty: true,
                screen_reader: false,
                max_fps: 1000,
                ..Default::default()
            }
            .with_kitty_keyboard(kitty),
        )
        .with_clock(move || now.get());
        let stdin = InputStream::with_raw_mode(queue.clone(), |_| Ok(()));
        let renderer =
            Renderer::mount_with_streams(dom, writer.clone(), stdin, io::sink(), options)?;
        Ok(Self {
            renderer: Some(renderer),
            writer,
            queue,
            clock,
            keys,
            steps: Vec::new(),
            raw_trace: String::new(),
        })
    }

    fn mark(&mut self, label: &str) -> String {
        let raw = self.writer.take();
        self.steps.push(format!("{label}={}", extract_kitty(&raw)));
        raw
    }

    fn advance(&mut self, millis: u64) -> io::Result<()> {
        let time = Duration::from_millis(millis);
        self.clock.set(time);
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.tick(time)?;
        }
        Ok(())
    }

    fn send(&mut self, chunk: &str) -> io::Result<()> {
        self.queue.push(chunk);
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.read_input()?;
        }
        Ok(())
    }

    fn suspend_and_mark(&mut self, label: &str, record_raw: bool) -> io::Result<()> {
        let writer = self.writer.clone();
        let mut suspended_raw = String::new();
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.suspend(|| {
                suspended_raw = writer.take();
            })?;
        }
        self.steps
            .push(format!("{label}={}", extract_kitty(&suspended_raw)));
        if record_raw {
            self.raw_trace.push_str(&suspended_raw);
            self.raw_trace.push('\0');
        }
        Ok(())
    }

    fn unmount(&mut self) -> io::Result<()> {
        if let Some(renderer) = self.renderer.take() {
            renderer.unmount()?;
        }
        Ok(())
    }

    fn finish(self) -> String {
        let suffix = if self.raw_trace.is_empty() {
            String::new()
        } else {
            format!("|raw={}", json_string(&self.raw_trace))
        };
        format!(
            "{}|keys={}{suffix}",
            self.steps.join(";"),
            self.keys.0.take().join(",")
        )
    }
}

fn run_lifecycle() -> io::Result<String> {
    let mut sections = Vec::new();

    {
        let mut s = Session::start(KittyKeyboardOptions::default(), true)?;
        s.mark("mount");
        s.advance(199)?;
        s.mark("t199");
        s.send("a\x1b[?0ub")?;
        s.mark("reply");
        s.send("\x1b[?1u")?;
        s.mark("dup");
        s.advance(200)?;
        s.advance(250)?;
        s.mark("after");
        s.unmount()?;
        s.mark("unmount");
        sections.push(format!("reply-before-deadline:{}", s.finish()));
    }

    {
        let mut s = Session::start(
            KittyKeyboardOptions::default()
                .with_flags(KittyFlags::REPORT_EVENT_TYPES | KittyFlags::REPORT_ASSOCIATED_TEXT),
            true,
        )?;
        s.mark("mount");
        s.advance(50)?;
        s.send("\x1b[?")?;
        s.mark("part1");
        s.advance(60)?;
        s.send("31u")?;
        s.mark("part2");
        s.advance(80)?;
        s.suspend_and_mark("suspend", false)?;
        s.mark("resume");
        s.unmount()?;
        s.mark("unmount");
        sections.push(format!("reply-split-and-suspend:{}", s.finish()));
    }

    {
        let mut s = Session::start(
            KittyKeyboardOptions::default().with_flags(KittyFlags::REPORT_EVENT_TYPES),
            true,
        )?;
        s.mark("mount");
        s.advance(199)?;
        s.mark("t199");
        s.advance(200)?;
        s.mark("t200");
        s.send("x\x1b[?1uy")?;
        s.mark("late");
        s.unmount()?;
        s.mark("unmount");
        sections.push(format!("reply-at-deadline:{}", s.finish()));
    }

    {
        let mut s = Session::start(KittyKeyboardOptions::default(), true)?;
        s.mark("mount");
        s.advance(250)?;
        s.send("\x1b[?1u")?;
        s.mark("late");
        s.suspend_and_mark("suspend", false)?;
        s.mark("resume");
        s.unmount()?;
        s.mark("unmount");
        sections.push(format!("reply-after-deadline:{}", s.finish()));
    }

    {
        let mut s = Session::start(
            KittyKeyboardOptions::default()
                .with_flags(KittyFlags::DISAMBIGUATE_ESCAPE_CODES | KittyFlags::REPORT_EVENT_TYPES),
            true,
        )?;
        s.mark("mount");
        s.advance(50)?;
        s.suspend_and_mark("suspend", false)?;
        s.mark("resume");
        s.advance(60)?;
        s.send("k\x1b[?1u")?;
        s.mark("after-cancel");
        s.advance(250)?;
        s.mark("after");
        s.unmount()?;
        s.mark("unmount");
        sections.push(format!("cancel-on-suspend:{}", s.finish()));
    }

    {
        let mut s = Session::start(KittyKeyboardOptions::default(), true)?;
        s.mark("mount");
        s.advance(50)?;
        s.unmount()?;
        s.mark("unmount");
        s.advance(250)?;
        s.mark("after");
        sections.push(format!("cancel-on-unmount:{}", s.finish()));
    }

    {
        let mut s = Session::start(
            KittyKeyboardOptions::enabled().with_flags(KittyFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES),
            true,
        )?;
        s.mark("mount");
        s.send("z\x1b[?1u")?;
        s.mark("reply");
        s.suspend_and_mark("suspend", false)?;
        s.mark("resume");
        s.unmount()?;
        s.mark("unmount");
        sections.push(format!("enabled-interactive-suspend:{}", s.finish()));
    }

    {
        let mut s = Session::start(
            KittyKeyboardOptions::enabled().with_flags(KittyFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES),
            false,
        )?;
        let mount = s.mark("mount");
        s.raw_trace.push_str(&mount);
        s.raw_trace.push('\0');
        s.suspend_and_mark("suspend", true)?;
        let resume = s.mark("resume");
        s.raw_trace.push_str(&resume);
        s.raw_trace.push('\0');
        s.unmount()?;
        let unmount = s.mark("unmount");
        s.raw_trace.push_str(&unmount);
        sections.push(format!("enabled-noninteractive-suspend:{}", s.finish()));
    }

    Ok(format!("{}\n", sections.join("\n")))
}

pub(super) fn run() -> io::Result<()> {
    let output = match env::args().nth(2).as_deref() {
        Some("matrix") => run_matrix()?,
        _ => run_lifecycle()?,
    };
    io::stdout().write_all(output.as_bytes())
}

// [spec:dtui:req:ink.input.kitty-mode/test]
#[test]
fn kitty_mode_negotiates_probes_deadlines_and_cleanup() -> Result<(), String> {
    struct Transcript {
        lifecycle: String,
        timeouts: [Option<Duration>; 4],
        matrix_outputs: Vec<String>,
    }

    fn probe_timeout(drive: fn(&mut Session)) -> Option<Duration> {
        let mut session = Session::start(KittyKeyboardOptions::default(), true).unwrap();
        drive(&mut session);
        let timeout = session.renderer.as_ref().unwrap().next_kitty_timeout();
        session.unmount().unwrap();
        timeout
    }

    fn capture(cases: &[(bool, bool, bool, Option<KittyKeyboardOptions>)]) -> Transcript {
        let lifecycle = run_lifecycle().unwrap();
        let timeouts = [
            probe_timeout(|_| {}),
            probe_timeout(|s| {
                s.advance(199).unwrap();
                s.send("\x1b[?1u").unwrap();
            }),
            probe_timeout(|s| s.advance(200).unwrap()),
            probe_timeout(|s| {
                s.advance(50).unwrap();
                s.suspend_and_mark("suspend", false).unwrap();
            }),
        ];

        let matrix_outputs = cases
            .iter()
            .map(|&(stdin_tty, stdout_tty, interactive, kitty)| {
                let writer = Capture::default();
                let mut options = Options {
                    columns: 20,
                    rows: 24,
                    interactive,
                    stdout_is_tty: stdout_tty,
                    screen_reader: false,
                    ..Default::default()
                };
                if let Some(kitty) = kitty {
                    options = options.with_kitty_keyboard(kitty);
                }
                let stdin = if stdin_tty {
                    InputStream::tty(io::empty())
                } else {
                    InputStream::from(io::empty())
                };
                let renderer = Renderer::mount_with_streams(
                    VirtualDom::new(ready),
                    writer.clone(),
                    stdin,
                    io::sink(),
                    options,
                )
                .unwrap();
                renderer.unmount().unwrap();
                writer.take()
            })
            .collect();

        Transcript {
            lifecycle,
            timeouts,
            matrix_outputs,
        }
    }

    fn verify(
        Transcript {
            lifecycle,
            timeouts,
            matrix_outputs,
        }: Transcript,
    ) -> Result<(), String> {
        let expected_lifecycle = concat!(
            "reply-before-deadline:mount=\x1b[?u;t199=;reply=\x1b[>1u;dup=;after=;unmount=\x1b[<u|keys=a,b\n",
            "reply-split-and-suspend:mount=\x1b[?u;part1=;part2=\x1b[>26u;suspend=\x1b[<u;resume=\x1b[>26u;unmount=\x1b[<u|keys=\n",
            "reply-at-deadline:mount=\x1b[?u;t199=;t200=;late=;unmount=|keys=x,y\n",
            "reply-after-deadline:mount=\x1b[?u;late=;suspend=;resume=;unmount=|keys=\n",
            "cancel-on-suspend:mount=\x1b[?u;suspend=;resume=;after-cancel=;after=;unmount=|keys=k\n",
            "cancel-on-unmount:mount=\x1b[?u;unmount=;after=|keys=\n",
            "enabled-interactive-suspend:mount=\x1b[>8u;reply=;suspend=\x1b[<u;resume=\x1b[>8u;unmount=\x1b[<u|keys=z\n",
            "enabled-noninteractive-suspend:mount=\x1b[>8u;suspend=;resume=;unmount=\x1b[<u|keys=|raw=\"\\u001b[>8u\\u0000\\u0000\\u0000\\u001b[<uready\\n\"\n",
        );
        if lifecycle != expected_lifecycle {
            return Err(format!(
                "lifecycle mismatch:\n  got:\n{lifecycle}\n  want:\n{expected_lifecycle}"
            ));
        }
        if timeouts != [Some(Duration::from_millis(200)), None, None, None] {
            return Err(format!("unexpected probe timeouts: {timeouts:?}"));
        }
        let [
            noninteractive_forced,
            pipe_forced,
            noninteractive_auto,
            omitted_tty,
        ] = matrix_outputs.as_slice()
        else {
            return Err(format!("unexpected matrix count {}", matrix_outputs.len()));
        };
        if noninteractive_forced != "\x1b[>2u\x1b[<uready\n" {
            return Err(format!(
                "noninteractive forced output: {noninteractive_forced:?}"
            ));
        }
        if !extract_kitty(pipe_forced).is_empty() {
            return Err(format!(
                "pipe forced emitted kitty controls: {pipe_forced:?}"
            ));
        }
        if noninteractive_auto != "ready\n" {
            return Err(format!(
                "noninteractive auto output: {noninteractive_auto:?}"
            ));
        }
        if !extract_kitty(omitted_tty).is_empty() {
            return Err(format!(
                "omitted mode emitted kitty controls: {omitted_tty:?}"
            ));
        }
        Ok(())
    }

    let cases = [
        (
            true,
            true,
            false,
            Some(KittyKeyboardOptions::enabled().with_flags(KittyFlags::REPORT_EVENT_TYPES)),
        ),
        (false, true, true, Some(KittyKeyboardOptions::enabled())),
        (true, true, false, Some(KittyKeyboardOptions::default())),
        (true, true, true, None),
    ];
    let transcript = capture(&cases);
    verify(transcript)
}
