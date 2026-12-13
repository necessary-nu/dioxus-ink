use dioxus_ink::prelude::*;
use std::{
    cell::{Cell, RefCell},
    io::{self, Write},
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

#[derive(Clone, Default)]
struct SlowWriter {
    events: Rc<RefCell<Vec<String>>>,
    bytes: Rc<RefCell<Vec<u8>>>,
    hold: Rc<Cell<bool>>,
    pending: Rc<Cell<bool>>,
    interactive: Rc<Cell<bool>>,
    saw_write: Rc<Cell<bool>>,
}

impl SlowWriter {
    fn new(interactive: bool) -> Self {
        Self {
            interactive: Rc::new(Cell::new(interactive)),
            ..Self::default()
        }
    }

    fn record(&self, event: impl Into<String>) {
        self.events.borrow_mut().push(event.into());
    }
}

impl Write for SlowWriter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.bytes.borrow_mut().extend_from_slice(data);
        if self.hold.get() {
            let is_shutdown = if self.interactive.get() {
                data.windows(6).any(|window| window == b"\x1b[?25h")
            } else {
                !data.is_empty()
            };
            if is_shutdown {
                self.pending.set(true);
                if !self.saw_write.replace(true) {
                    self.record("W_SHUTDOWN");
                }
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
            self.record("A_SHUTDOWN");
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
            } else if let Some(flag) = value.downcast_ref::<bool>() {
                format!("bool:{flag}")
            } else if let Some(text) = value.downcast_ref::<String>() {
                format!("str:{text}")
            } else {
                format!("other:{}", value.type_name())
            }
        }
        ExitResult::Error(error) => format!("err:{error}"),
    }
}

fn poll_once(waiter: &mut ExitWaiter) -> Poll<ExitResult> {
    let mut cx = Context::from_waker(Waker::noop());
    Pin::new(waiter).poll(&mut cx)
}

#[derive(Clone, PartialEq)]
struct ExplicitProps {
    case_code: u8,
}

#[component]
fn ExplicitApp(props: ExplicitProps) -> Element {
    let app = use_app();
    let code = props.case_code;
    use_input(true, move |_| {
        match code {
            1 => app.exit_empty(),
            2 => app.exit_value(0i32),
            3 => app.exit_value("saved".to_owned()),
            4 => app.exit_value(false),
            5 => app.exit_error(io::Error::other("aborted")),
            _ => {}
        }
        app.exit_value("ignored".to_owned());
    });
    rsx! { text { "live" } }
}

fn run_explicit(name: &str, case_code: u8) -> io::Result<String> {
    let writer = SlowWriter::new(true);
    let options = Options {
        columns: 20,
        rows: 10,
        interactive: true,
        stdout_is_tty: true,
        screen_reader: false,
        ..Options::default()
    };
    let mut renderer = Renderer::mount(
        VirtualDom::new_with_props(ExplicitApp, ExplicitProps { case_code }),
        writer.clone(),
        options,
    )?;
    renderer.wait_until_render_flush()?;
    writer.events.borrow_mut().clear();

    let mut waiter = renderer.exit_waiter();
    let mut second = renderer.exit_waiter();
    let mut settled = 0usize;

    writer.hold.set(true);
    if case_code == 0 {
        renderer.begin_unmount()?;
    } else {
        renderer.input(Input::Key(Key::press(KeyCode::Char('x'))))?;
    }
    assert_eq!(
        renderer.wait_until_exit().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    if poll_once(&mut waiter).is_ready() {
        settled += 1;
    }
    let before_ack = settled;
    writer.record("BEFORE_ACK");

    writer.hold.set(false);
    let outcome = renderer.wait_until_exit()?;
    if let Poll::Ready(first_outcome) = poll_once(&mut waiter) {
        settled += 1;
        writer.record("SETTLED");
        assert_eq!(classify(&first_outcome), classify(&outcome));
    }
    let Poll::Ready(second_outcome) = poll_once(&mut second) else {
        return Err(io::Error::other("second waiter remained pending"));
    };
    let repeat_outcome = renderer.wait_until_exit()?;
    assert_eq!(classify(&second_outcome), classify(&repeat_outcome));

    let bytes = String::from_utf8_lossy(&writer.bytes.borrow()).into_owned();
    let order = writer.events.borrow().join(",");
    Ok(format!(
        "{name}\0{}\0{before_ack}\0{settled}\0{}\0{order}\0{bytes}",
        classify(&outcome),
        classify(&second_outcome),
    ))
}

fn run_idle(name: &str, interactive: bool) -> io::Result<String> {
    #[component]
    fn IdleLabel(label: &'static str) -> Element {
        rsx! { text { "{label}" } }
    }

    let label = if interactive { "idle-tty" } else { "idle-pipe" };
    let writer = SlowWriter::new(interactive);
    let options = Options {
        columns: 20,
        rows: 10,
        interactive,
        stdout_is_tty: interactive,
        screen_reader: false,
        ..Options::default()
    };
    let mut renderer = Renderer::mount(
        VirtualDom::new_with_props(IdleLabel, IdleLabelProps { label }),
        writer.clone(),
        options,
    )?;
    if interactive {
        renderer.wait_until_render_flush()?;
    }
    writer.events.borrow_mut().clear();

    let mut waiter = renderer.exit_waiter();
    let mut settled = 0usize;
    writer.hold.set(true);
    assert_eq!(
        renderer.wait_until_exit().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    if poll_once(&mut waiter).is_ready() {
        settled += 1;
    }
    let before_ack = settled;
    writer.record("BEFORE_ACK");

    writer.hold.set(false);
    let outcome = renderer.wait_until_exit()?;
    if let Poll::Ready(first_outcome) = poll_once(&mut waiter) {
        settled += 1;
        writer.record("SETTLED");
        assert_eq!(classify(&first_outcome), classify(&outcome));
    }
    let bytes = String::from_utf8_lossy(&writer.bytes.borrow()).into_owned();
    let order = writer.events.borrow().join(",");
    Ok(format!(
        "{name}\0{}\0{before_ack}\0{settled}\0{}\0{order}\0{bytes}",
        classify(&outcome),
        classify(&outcome),
    ))
}

fn run_active_then_idle() -> io::Result<String> {
    fn toggle() -> Element {
        let mut active = use_signal(|| true);
        use_input(active(), move |key| {
            if key.code == KeyCode::Char('d') {
                active.set(false);
            }
        });
        let label = if active() { "listening" } else { "finished" };
        rsx! { text { "{label}" } }
    }

    let writer = SlowWriter::new(true);
    let options = Options {
        columns: 20,
        rows: 10,
        interactive: true,
        stdout_is_tty: true,
        screen_reader: false,
        ..Options::default()
    };
    let mut renderer = Renderer::mount(VirtualDom::new(toggle), writer.clone(), options)?;
    renderer.wait_until_render_flush()?;
    writer.events.borrow_mut().clear();

    let mut waiter = renderer.exit_waiter();
    let mut settled = 0usize;

    assert_eq!(
        renderer.wait_until_exit().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    if poll_once(&mut waiter).is_ready() {
        settled += 1;
    }
    writer.record(format!("ACTIVE_{settled}"));

    renderer.input(Input::Key(Key::press(KeyCode::Char('d'))))?;
    renderer.wait_until_render_flush()?;

    writer.hold.set(true);
    assert_eq!(
        renderer.wait_until_exit().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    if poll_once(&mut waiter).is_ready() {
        settled += 1;
    }
    let before_ack = settled;
    writer.record("BEFORE_ACK");

    writer.hold.set(false);
    let outcome = renderer.wait_until_exit()?;
    if let Poll::Ready(first_outcome) = poll_once(&mut waiter) {
        settled += 1;
        writer.record("SETTLED");
        assert_eq!(classify(&first_outcome), classify(&outcome));
    }
    let bytes = String::from_utf8_lossy(&writer.bytes.borrow()).into_owned();
    let order = writer.events.borrow().join(",");
    Ok(format!(
        "active-then-idle\0{}\0{before_ack}\0{settled}\0{}\0{order}\0{bytes}",
        classify(&outcome),
        classify(&outcome),
    ))
}

pub(super) fn run_pty_idle() -> io::Result<()> {
    fn pty_idle() -> Element {
        rsx! { text { "pty-idle" } }
    }
    dioxus_ink::runtime::run(pty_idle)?;
    Ok(())
}

pub(super) fn run() -> io::Result<()> {
    let mut records = Vec::new();
    for (name, code) in [
        ("empty", 1),
        ("zero", 2),
        ("string", 3),
        ("bool", 4),
        ("error", 5),
        ("manual", 0),
    ] {
        records.push(run_explicit(name, code)?);
    }
    records.push(run_idle("idle-pipe", false)?);
    records.push(run_idle("idle-interactive", true)?);
    records.push(run_active_then_idle()?);
    io::stdout().write_all(records.join("\x01").as_bytes())
}
