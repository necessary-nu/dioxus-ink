use super::flush::strip_ansi;
use dioxus_tui::{
    prelude::*,
    runtime::{App, FrameOptions},
};
use std::{
    cell::{Cell, RefCell},
    future::Future,
    io::{self, Write},
    pin::Pin,
    rc::Rc,
    sync::{Arc, Mutex},
    task::{Context, Poll, Wake, Waker},
    time::Duration,
};

#[derive(Clone, Copy)]
enum HoldMode {
    Content,
    ShutdownTty,
    Pipe,
}

#[derive(Clone)]
struct DelayedWriter {
    mode: HoldMode,
    events: Rc<RefCell<Vec<String>>>,
    bytes: Rc<RefCell<Vec<u8>>>,
    hold: Rc<Cell<bool>>,
    pending: Rc<Cell<bool>>,
    fail: Rc<Cell<bool>>,
}

impl DelayedWriter {
    fn new(mode: HoldMode) -> Self {
        Self {
            mode,
            events: Rc::new(RefCell::new(Vec::new())),
            bytes: Rc::new(RefCell::new(Vec::new())),
            hold: Rc::new(Cell::new(false)),
            pending: Rc::new(Cell::new(false)),
            fail: Rc::new(Cell::new(false)),
        }
    }

    fn record(&self, event: impl Into<String>) {
        self.events.borrow_mut().push(event.into());
    }
}

impl Write for DelayedWriter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.fail.get() {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed"));
        }
        self.bytes.borrow_mut().extend_from_slice(data);
        let text = strip_ansi(&String::from_utf8_lossy(data));
        let text = text.trim();
        let is_show = data.windows(6).any(|window| window == b"\x1b[?25h");
        if matches!(self.mode, HoldMode::Content) && !text.is_empty() {
            self.record(format!("W:{text}"));
            if self.hold.get() {
                self.pending.set(true);
            } else {
                self.record("A");
            }
        } else if self.hold.get() {
            let should_hold = match self.mode {
                HoldMode::Content => false,
                HoldMode::ShutdownTty => is_show,
                HoldMode::Pipe => !data.is_empty(),
            };
            if should_hold {
                self.pending.set(true);
            }
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.fail.get() {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed"));
        }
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

struct TagWaker {
    tag: &'static str,
    log: Arc<Mutex<Vec<&'static str>>>,
}

impl Wake for TagWaker {
    fn wake(self: Arc<Self>) {
        self.log.lock().unwrap().push(self.tag);
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.log.lock().unwrap().push(self.tag);
    }
}

fn tag_waker(tag: &'static str, log: &Arc<Mutex<Vec<&'static str>>>) -> Waker {
    Waker::from(Arc::new(TagWaker {
        tag,
        log: log.clone(),
    }))
}

fn poll_with<F: Future + Unpin>(future: &mut F, waker: &Waker) -> Poll<F::Output> {
    let mut cx = Context::from_waker(waker);
    Pin::new(future).poll(&mut cx)
}

#[derive(Props, Clone)]
struct SceneProps {
    active: bool,
    app: Rc<Cell<Option<App>>>,
    cleanup_ran: Rc<Cell<bool>>,
    cleanup_flush: Rc<RefCell<Option<RenderFlush>>>,
}

impl PartialEq for SceneProps {
    fn eq(&self, other: &Self) -> bool {
        self.active == other.active
            && Rc::ptr_eq(&self.app, &other.app)
            && Rc::ptr_eq(&self.cleanup_ran, &other.cleanup_ran)
            && Rc::ptr_eq(&self.cleanup_flush, &other.cleanup_flush)
    }
}

#[component]
fn Detail(active: bool) -> Element {
    if active {
        suspend(spawn(std::future::pending::<()>()))?;
    }
    rsx! { text { "idle" } }
}

#[component]
fn View(props: SceneProps) -> Element {
    let app = use_app();
    props.app.set(Some(app));
    let cleanup_ran = props.cleanup_ran.clone();
    let cleanup_flush = props.cleanup_flush.clone();
    use_drop(move || {
        cleanup_ran.set(true);
        *cleanup_flush.borrow_mut() = Some(app.wait_until_render_flush());
    });
    rsx! {
        SuspenseBoundary {
            fallback: |_| rsx! { text { "loading" } },
            Detail { active: props.active }
        }
    }
}

struct SceneSlots {
    app: Rc<Cell<Option<App>>>,
    cleanup_ran: Rc<Cell<bool>>,
    cleanup_flush: Rc<RefCell<Option<RenderFlush>>>,
}

impl SceneSlots {
    fn new() -> Self {
        Self {
            app: Rc::new(Cell::new(None)),
            cleanup_ran: Rc::new(Cell::new(false)),
            cleanup_flush: Rc::new(RefCell::new(None)),
        }
    }

    fn props(&self, active: bool) -> SceneProps {
        SceneProps {
            active,
            app: self.app.clone(),
            cleanup_ran: self.cleanup_ran.clone(),
            cleanup_flush: self.cleanup_flush.clone(),
        }
    }
}

fn classify_exit(outcome: &ExitResult) -> String {
    match outcome {
        ExitResult::Empty => "empty".into(),
        ExitResult::Value(value) => format!("other:{}", value.type_name()),
        ExitResult::Error(error) => format!("err:{error}"),
    }
}

fn run_suspended_commit() -> io::Result<String> {
    let writer = DelayedWriter::new(HoldMode::Content);
    let on_render = writer.events.clone();
    let config: FrameOptions = Options {
        columns: 40,
        rows: 10,
        interactive: true,
        stdout_is_tty: true,
        screen_reader: false,
        concurrent: true,
        max_fps: 1,
        ..Options::default()
    }
    .with_on_render(move |_| on_render.borrow_mut().push("C".into()))
    .with_clock(|| Duration::ZERO);

    let slots = SceneSlots::new();
    let mut renderer = Renderer::mount_root(
        Root::with_props(View, slots.props(false)),
        writer.clone(),
        config,
    )?;
    renderer.wait_until_render_flush()?;
    let app = slots.app.take().unwrap();
    writer.events.borrow_mut().clear();

    let mut f_before = renderer.render_flush_waiter();
    let mut f_app = app.wait_until_render_flush();
    renderer.rerender(Root::with_props(View, slots.props(true)))?;
    let mut f_after = renderer.render_flush_waiter();

    let settled_before_commit = [&mut f_before, &mut f_app, &mut f_after]
        .into_iter()
        .map(|flush| usize::from(poll_with(flush, &Waker::noop()).is_ready()))
        .sum::<usize>();
    writer.record("BEFORE_COMMIT");

    writer.hold.set(true);
    assert_eq!(
        renderer.wait_until_render_flush().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    let settled_before_ack = [&mut f_before, &mut f_app, &mut f_after]
        .into_iter()
        .map(|flush| usize::from(poll_with(flush, &Waker::noop()).is_ready()))
        .sum::<usize>();
    writer.record("BEFORE_ACK");

    writer.hold.set(false);
    renderer.wait_until_render_flush()?;
    for (tag, flush) in [
        ("F_BEFORE", &mut f_before),
        ("F_APP", &mut f_app),
        ("F_AFTER", &mut f_after),
    ] {
        if poll_with(flush, &Waker::noop()).is_ready() {
            writer.record(tag);
        }
    }

    let trace = writer.events.borrow().join(" ");
    renderer.unmount()?;
    let bytes = String::from_utf8_lossy(&writer.bytes.borrow()).into_owned();
    Ok(format!(
        "suspended-commit\0{settled_before_commit}\0{settled_before_ack}\0{trace}\0{bytes}"
    ))
}

fn run_unmount_before_mount() -> io::Result<String> {
    let writer = DelayedWriter::new(HoldMode::ShutdownTty);
    let options = Options {
        columns: 40,
        rows: 10,
        interactive: true,
        stdout_is_tty: true,
        screen_reader: false,
        concurrent: true,
        ..Options::default()
    };
    let mut renderer = Renderer::mount(
        VirtualDom::new(|| rsx! { text { "boot" } }),
        writer.clone(),
        options,
    )?;

    let wakes = Arc::new(Mutex::new(Vec::new()));
    let mut exit_waiter = renderer.exit_waiter();
    let mut f_before = renderer.render_flush_waiter();
    let settled_before_unmount =
        usize::from(poll_with(&mut exit_waiter, &tag_waker("EXIT", &wakes)).is_ready())
            + usize::from(poll_with(&mut f_before, &tag_waker("F_BEFORE", &wakes)).is_ready());

    writer.hold.set(true);
    renderer.begin_unmount()?;
    let mut f_during = renderer.render_flush_waiter();
    assert_eq!(
        renderer.wait_until_render_flush().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );

    let settled_before_ack = usize::from(exit_waiter.is_settled())
        + usize::from(f_before.is_settled())
        + usize::from(poll_with(&mut f_during, &tag_waker("F_DURING", &wakes)).is_ready());

    writer.hold.set(false);
    renderer.wait_until_render_flush()?;
    let Poll::Ready(outcome) = poll_with(&mut exit_waiter, &Waker::noop()) else {
        return Err(io::Error::other("exit waiter stayed pending"));
    };
    let settled = 1 + [&mut f_before, &mut f_during]
        .into_iter()
        .map(|flush| usize::from(poll_with(flush, &Waker::noop()).is_ready()))
        .sum::<usize>();
    let order = wakes.lock().unwrap().clone();
    let exit_first = order.first() == Some(&"EXIT")
        && ["F_BEFORE", "F_DURING"]
            .iter()
            .all(|tag| order.contains(tag));

    let mut f_after = renderer.render_flush_waiter();
    let post_exit = usize::from(
        renderer.wait_until_render_flush().is_ok()
            && poll_with(&mut f_after, &Waker::noop()).is_ready(),
    );
    let _ = renderer.unmount();

    Ok(format!(
        "unmount-before-mount\0{}\0{settled_before_unmount}\0{settled_before_ack}\0{exit_first}\0{settled}\0{post_exit}",
        classify_exit(&outcome),
    ))
}

#[derive(Clone, Copy)]
enum UnmountCase {
    SuspendedUnmount,
    ErrorExit,
    PipeUnmount,
    BrokenWriter,
}

fn run_unmount_case(case: UnmountCase) -> io::Result<String> {
    let interactive = !matches!(case, UnmountCase::PipeUnmount);
    let mode = if interactive {
        HoldMode::ShutdownTty
    } else {
        HoldMode::Pipe
    };
    let writer = DelayedWriter::new(mode);
    let options = Options {
        columns: 40,
        rows: 10,
        interactive,
        stdout_is_tty: interactive,
        screen_reader: false,
        concurrent: true,
        ..Options::default()
    };
    let slots = SceneSlots::new();
    let mut renderer = Renderer::mount_root(
        Root::with_props(View, slots.props(false)),
        writer.clone(),
        options,
    )?;
    renderer.wait_until_render_flush()?;
    let app = slots.app.take().unwrap();

    let wakes = Arc::new(Mutex::new(Vec::new()));
    let mut exit_waiter = renderer.exit_waiter();
    let mut f_before = renderer.render_flush_waiter();
    let mut f_app =
        matches!(case, UnmountCase::SuspendedUnmount).then(|| app.wait_until_render_flush());
    renderer.rerender(Root::with_props(View, slots.props(true)))?;

    let mut settled_before_unmount =
        usize::from(poll_with(&mut exit_waiter, &tag_waker("EXIT", &wakes)).is_ready())
            + usize::from(poll_with(&mut f_before, &tag_waker("F_BEFORE", &wakes)).is_ready());
    if let Some(flush) = f_app.as_mut()
        && poll_with(flush, &tag_waker("F_APP", &wakes)).is_ready()
    {
        settled_before_unmount += 1;
    }

    match case {
        UnmountCase::BrokenWriter => {
            writer.fail.set(true);
            renderer.begin_unmount()?;
        }
        UnmountCase::ErrorExit => {
            writer.hold.set(true);
            app.exit_error(io::Error::other("boom"));
            assert_eq!(
                renderer.wait_until_render_flush().unwrap_err().kind(),
                io::ErrorKind::WouldBlock
            );
        }
        UnmountCase::SuspendedUnmount | UnmountCase::PipeUnmount => {
            writer.hold.set(true);
            renderer.begin_unmount()?;
            assert_eq!(
                renderer.wait_until_render_flush().unwrap_err().kind(),
                io::ErrorKind::WouldBlock
            );
        }
    }

    let mut f_cleanup = slots.cleanup_flush.borrow_mut().take().unwrap();
    let mut f_during = renderer.render_flush_waiter();
    let mut settled_before_ack = 0usize;
    if !matches!(case, UnmountCase::BrokenWriter) {
        settled_before_ack += usize::from(exit_waiter.is_settled());
        settled_before_ack += usize::from(f_before.is_settled());
        if let Some(flush) = f_app.as_ref() {
            settled_before_ack += usize::from(flush.is_settled());
        }
        settled_before_ack +=
            usize::from(poll_with(&mut f_cleanup, &tag_waker("F_CLEANUP", &wakes)).is_ready());
        settled_before_ack +=
            usize::from(poll_with(&mut f_during, &tag_waker("F_DURING", &wakes)).is_ready());

        writer.hold.set(false);
        renderer.wait_until_render_flush()?;
    }

    let Poll::Ready(outcome) = poll_with(&mut exit_waiter, &Waker::noop()) else {
        return Err(io::Error::other("exit waiter stayed pending"));
    };
    let mut settled = 1usize;
    for flush in [&mut f_before, &mut f_cleanup, &mut f_during] {
        if poll_with(flush, &Waker::noop()).is_ready() {
            settled += 1;
        }
    }
    if let Some(flush) = f_app.as_mut()
        && poll_with(flush, &Waker::noop()).is_ready()
    {
        settled += 1;
    }

    let order = wakes.lock().unwrap().clone();
    let required: &[&str] = match case {
        UnmountCase::SuspendedUnmount => &["F_BEFORE", "F_APP", "F_CLEANUP", "F_DURING"],
        UnmountCase::ErrorExit | UnmountCase::PipeUnmount => &["F_BEFORE", "F_CLEANUP", "F_DURING"],
        UnmountCase::BrokenWriter => &["F_BEFORE"],
    };
    let exit_first =
        order.first() == Some(&"EXIT") && required.iter().all(|tag| order.contains(tag));

    let mut f_after = renderer.render_flush_waiter();
    let mut post_exit = usize::from(
        renderer.wait_until_render_flush().is_ok()
            && poll_with(&mut f_after, &Waker::noop()).is_ready(),
    );
    if matches!(case, UnmountCase::SuspendedUnmount | UnmountCase::ErrorExit) {
        let mut f_app_after = app.wait_until_render_flush();
        post_exit += usize::from(poll_with(&mut f_app_after, &Waker::noop()).is_ready());
    }
    let _ = renderer.unmount();

    let name = match case {
        UnmountCase::SuspendedUnmount => "suspended-unmount",
        UnmountCase::ErrorExit => "error-exit",
        UnmountCase::PipeUnmount => "pipe-unmount",
        UnmountCase::BrokenWriter => "broken-writer",
    };
    let outcome_str = classify_exit(&outcome);
    match case {
        UnmountCase::SuspendedUnmount | UnmountCase::ErrorExit => Ok(format!(
            "{name}\0{outcome_str}\0{settled_before_unmount}\0{settled_before_ack}\0{exit_first}\0{settled}\0{post_exit}\0{}",
            slots.cleanup_ran.get(),
        )),
        UnmountCase::PipeUnmount => Ok(format!(
            "{name}\0{outcome_str}\0{settled_before_unmount}\0{settled_before_ack}\0{exit_first}\0{settled}\0{post_exit}",
        )),
        UnmountCase::BrokenWriter => Ok(format!(
            "{name}\0{outcome_str}\0{settled_before_unmount}\0{exit_first}\0{settled}\0{post_exit}",
        )),
    }
}

pub(super) fn run() -> io::Result<()> {
    let records = [
        run_suspended_commit()?,
        run_unmount_case(UnmountCase::SuspendedUnmount)?,
        run_unmount_before_mount()?,
        run_unmount_case(UnmountCase::ErrorExit)?,
        run_unmount_case(UnmountCase::PipeUnmount)?,
        run_unmount_case(UnmountCase::BrokenWriter)?,
    ];
    io::stdout().write_all(records.join("\x01").as_bytes())
}
