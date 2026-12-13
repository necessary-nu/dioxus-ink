use dioxus_tui::{prelude::*, runtime::FrameOptions};
use std::{
    cell::{Cell, RefCell},
    io::{self, Write},
    rc::Rc,
    time::Duration,
};

#[derive(Clone, Default)]
struct DelayedWriter {
    events: Rc<RefCell<Vec<String>>>,
    bytes: Rc<RefCell<Vec<u8>>>,
    hold: Rc<Cell<bool>>,
    pending: Rc<Cell<bool>>,
}

impl DelayedWriter {
    fn record(&self, event: impl Into<String>) {
        self.events.borrow_mut().push(event.into());
    }
}

impl Write for DelayedWriter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.bytes.borrow_mut().extend_from_slice(data);
        let text = strip_ansi(&String::from_utf8_lossy(data));
        let text = text.trim();
        if !text.is_empty() {
            self.record(format!("W:{text}"));
            if self.hold.get() {
                self.pending.set(true);
            } else {
                self.record("A");
            }
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.pending.get() {
            if self.hold.get() {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            self.pending.set(false);
            self.record("A");
        }
        Ok(())
    }
}

pub(super) fn strip_ansi(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
            continue;
        }
        out.push(ch);
    }
    out
}

#[derive(Clone, PartialEq)]
struct PanelProps {
    events: Rc<RefCell<Vec<String>>>,
    app_waits: bool,
    write_note: bool,
}

#[component]
fn Panel(props: PanelProps) -> Element {
    let mut step = use_signal(|| 0u32);
    let mut derived = use_signal(|| false);
    let app = use_app();
    let stdout = use_stdout();
    use_input(true, move |_| step += 1);
    let events = props.events.clone();
    let app_waits = props.app_waits;
    let write_note = props.write_note;
    use_effect(move || {
        let current = step();
        let fx = derived();
        events.borrow_mut().push(format!("E:{current}:{fx}"));
        if current == 1 && !fx {
            if write_note {
                stdout.write("note\n");
            }
            derived.set(true);
            if app_waits {
                let events = events.clone();
                spawn(async move {
                    app.wait_until_render_flush().await;
                    events.borrow_mut().push("P1".into());
                });
            }
        } else if current == 2 && app_waits {
            let events = events.clone();
            spawn(async move {
                app.wait_until_render_flush().await;
                events.borrow_mut().push("P2".into());
            });
        }
    });
    let suffix = if derived() { "!" } else { "" };
    rsx! { text { "v{step}{suffix}" } }
}

fn run_mode(mode: &str) -> io::Result<String> {
    let interactive = mode != "pipe";
    let host_waits = mode != "app";
    let app_waits = mode != "host";
    let writer = DelayedWriter::default();
    let events = writer.events.clone();
    let callback = events.clone();
    let clock = Rc::new(Cell::new(0u64));
    let read_clock = clock.clone();
    let options = Options {
        columns: 20,
        rows: 24,
        interactive,
        stdout_is_tty: interactive,
        screen_reader: false,
        max_fps: 1,
        ..Options::default()
    };
    let config: FrameOptions = options
        .with_on_render(move |_| callback.borrow_mut().push("C".into()))
        .with_clock(move || Duration::from_millis(read_clock.get()));
    let dom = VirtualDom::new_with_props(
        Panel,
        PanelProps {
            events: events.clone(),
            app_waits,
            write_note: !interactive,
        },
    );
    let mut renderer = Renderer::mount(dom, writer.clone(), config)?;
    renderer.wait_until_render_flush()?;
    writer.events.borrow_mut().clear();

    writer.hold.set(true);
    clock.set(1);
    renderer.input(Input::Key(Key::press(KeyCode::Char('x'))))?;
    if host_waits {
        assert_eq!(
            renderer.wait_until_render_flush().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
    } else {
        renderer.tick(Duration::from_millis(1))?;
    }
    writer.record("BEFORE_ACK");
    writer.hold.set(false);
    if host_waits {
        renderer.wait_until_render_flush()?;
        writer.record("H1");
    } else {
        renderer.tick(Duration::from_millis(2))?;
    }

    if mode == "both" {
        renderer.wait_until_render_flush()?;
        writer.record("H_IDLE");
        writer.hold.set(true);
        clock.set(3);
        renderer.input(Input::Key(Key::press(KeyCode::Char('x'))))?;
        assert_eq!(
            renderer.wait_until_render_flush().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        writer.record("BEFORE_ACK2");
        writer.hold.set(false);
        renderer.wait_until_render_flush()?;
        writer.record("H2");
    }

    let trace = writer.events.borrow().join(" ");
    let before_unmount = String::from_utf8_lossy(&writer.bytes.borrow()).into_owned();
    renderer.unmount()?;
    let bytes = String::from_utf8_lossy(&writer.bytes.borrow()).into_owned();
    Ok(format!("{trace}\0{before_unmount}\0{bytes}"))
}

pub(super) fn run() -> io::Result<()> {
    let mut results = Vec::new();
    for mode in ["host", "app", "both", "pipe"] {
        results.push(run_mode(mode)?);
    }
    io::stdout().write_all(results.join("\x01").as_bytes())
}
