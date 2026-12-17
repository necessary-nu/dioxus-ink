mod cleanup;
mod concurrent;
mod console;
mod cursor;
mod errors;
mod exit;

mod flush;
mod frames;
mod pipe;
mod priority;
mod raw;
mod refs;
mod scheduler;
mod scroll_batch;
mod sessions;
mod streams;
pub(crate) mod string;
mod suspend;
mod window;
mod writers;

pub use concurrent::{Transition, start_transition, use_deferred_value, use_transition};
pub use console::{
    ConsoleStream, ConsoleWriter, console_debug, console_error, console_info, console_log,
    console_warn, console_write, with_console_sink,
};
pub use cursor::use_cursor;
pub use errors::{ErrorOverview, ErrorReport, StackFrame};
pub use exit::{ExitResult, ExitValue, ExitWaiter};
pub use flush::RenderFlush;
pub use priority::{EventPriority, current_update_priority, discrete_updates};
pub use string::{
    LayoutCleanup, LayoutEffectOutput, render_to_string, try_render_dom_to_string,
    try_render_to_string, use_layout_effect,
};
pub use suspend::{SuspendFuture, TerminalSuspension};
pub(crate) use writers::Channel;
pub use writers::{OutputStream, use_stderr, use_stdout};

pub use frames::FrameOptions;
use frames::Update;
pub use raw::{InputStream, Stdin, use_stdin, use_stdin_data};
pub use refs::{
    BoxMetrics, BoxMetricsTarget, BoxRef, measure_element, use_box_metrics, use_box_ref,
};
pub use sessions::{
    KeyedOutput, OutputKey, REUSE_WARNING, Root, Session, SessionOutput, SharedOutput, render,
    render_with_streams,
};

use crate::{
    Frame, Metrics,
    input::{Input, Key, KeyCode, KeyKind, Mouse, MouseButton, MouseKind, dispatch_input},
    output::{Options, Output},
    tree::TerminalTree,
};
use crossterm::event::{
    self, Event, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers, MouseButton as CtMouseButton,
    MouseEvent, MouseEventKind,
};
use dioxus_core::prelude::*;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    io::{self, IsTerminal, Write},
    rc::Rc,
    task::{Context, Waker},
    time::{Duration, Instant},
};

#[derive(Default)]
struct Requests {
    logs: Rc<RefCell<Vec<writers::Message>>>,
    exit: Option<ExitResult>,
    exit_locked: bool,
    flush: flush::Queue,
    suspend: suspend::Queue,
}

#[derive(Default)]
struct SelectionState {
    range: Option<crate::TextSelection>,
    style: crate::SelectionStyle,
    dirty: bool,
    cells: Vec<Vec<String>>,
}

#[derive(Clone, Copy)]
pub struct App {
    requests: CopyValue<Requests>,
    cursor: CopyValue<cursor::CursorState>,
    selection: CopyValue<SelectionState>,
    size: Signal<(usize, usize)>,
    cell_size: Signal<(u16, u16)>,
    graphics: crate::GraphicsProtocol,
    metrics: Signal<BTreeMap<String, Metrics>>,
    animations: CopyValue<scheduler::Scheduler>,
    concurrent: CopyValue<concurrent::Concurrent>,
    layout_effects: CopyValue<string::LayoutEffects>,
    pub(crate) screen_reader: bool,
    pub(crate) headless: bool,
}

impl App {
    pub(crate) fn new(options: Options) -> Self {
        Self {
            requests: CopyValue::new_in_scope(Requests::default(), ScopeId::ROOT),
            cursor: CopyValue::new_in_scope(cursor::CursorState::default(), ScopeId::ROOT),
            selection: CopyValue::new_in_scope(SelectionState::default(), ScopeId::ROOT),
            size: Signal::new_in_scope((options.columns, options.rows), ScopeId::ROOT),
            cell_size: Signal::new_in_scope(window::cell_pixel_size(), ScopeId::ROOT),
            graphics: options
                .graphics
                .resolve(options.interactive && options.stdout_is_tty && !options.debug),
            metrics: Signal::new_in_scope(BTreeMap::new(), ScopeId::ROOT),
            animations: CopyValue::new_in_scope(
                scheduler::Scheduler::new(options.render_throttle()),
                ScopeId::ROOT,
            ),
            concurrent: CopyValue::new_in_scope(concurrent::Concurrent::default(), ScopeId::ROOT),
            layout_effects: CopyValue::new_in_scope(
                string::LayoutEffects::default(),
                ScopeId::ROOT,
            ),
            screen_reader: options.screen_reader,
            headless: false,
        }
    }

    // [spec:dtui:req:ink.runtime.string]
    pub(super) fn headless() -> Self {
        let (columns, rows) = window::resolve(0, 0, window::detect);
        Self {
            headless: true,
            ..Self::new(Options {
                columns,
                rows,
                // Ink's string renderer has no live accessibility context.
                screen_reader: false,
                ..Default::default()
            })
        }
    }

    pub fn exit(self, result: io::Result<i32>) {
        self.request_exit(ExitResult::from(result));
    }

    pub fn log(self, message: impl Into<String>) {
        self.enqueue(writers::Message::Log(message.into()));
    }

    pub fn log_error(self, message: impl Into<String>) {
        self.enqueue(writers::Message::Error(message.into()));
    }

    pub fn set_selection(mut self, selection: Option<crate::TextSelection>) {
        if let Ok(mut state) = self.selection.try_write()
            && state.range != selection
        {
            state.range = selection;
            state.dirty = true;
        }
    }

    pub fn set_selection_style(mut self, style: crate::SelectionStyle) {
        if let Ok(mut state) = self.selection.try_write()
            && state.style != style
        {
            state.style = style;
            if state.range.is_some() {
                state.dirty = true;
            }
        }
    }

    pub fn selection(self) -> Option<crate::TextSelection> {
        self.selection.try_read().ok().and_then(|s| s.range)
    }

    pub fn extract_selection(self, selection: crate::TextSelection) -> String {
        self.selection
            .try_read()
            .map(|s| crate::selection::extract_cells_text(&s.cells, selection))
            .unwrap_or_default()
    }

    pub fn selected_text(self) -> Option<String> {
        let state = self.selection.try_read().ok()?;
        let range = state.range?;
        Some(crate::selection::extract_cells_text(&state.cells, range))
    }

    /// Write `text` to the terminal clipboard via OSC 52 (`ESC ] 52 ; c ; <base64> BEL`).
    pub fn copy_to_clipboard(self, text: &str) {
        self.enqueue(writers::Message::Bytes {
            channel: writers::Channel::Stdout,
            data: crate::osc52_copy(text).into_bytes(),
            restore: false,
        });
    }

    fn take_selection_dirty(mut self) -> bool {
        self.selection
            .try_write()
            .map(|mut s| std::mem::take(&mut s.dirty))
            .unwrap_or(false)
    }

    fn active_selection(self) -> Option<(crate::TextSelection, crate::SelectionStyle)> {
        let state = self.selection.try_read().ok()?;
        Some((state.range?, state.style.clone()))
    }

    fn sync_frame_cells(mut self, frame: &Frame) {
        if let Ok(mut state) = self.selection.try_write() {
            state.cells = frame
                .rows
                .iter()
                .map(|row| row.iter().map(|cell| cell.symbol.clone()).collect())
                .collect();
        }
    }

    fn enqueue(self, message: writers::Message) {
        if self.headless {
            return;
        }
        if let Ok(requests) = self.requests.try_read() {
            if requests.suspend.is_suspended() {
                return;
            }
            requests.logs.borrow_mut().push(message);
        }
    }
}

pub fn use_app() -> App {
    use_root_context(|| App::new(Options::default()))
}

pub fn use_window_size() -> (usize, usize) {
    *use_app().size.read()
}

/// Terminal cell dimensions in pixels `(cell_width, cell_height)` from `TIOCGWINSZ` (defaults to `(10, 20)`).
pub fn use_cell_size() -> (u16, u16) {
    *use_app().cell_size.read()
}

/// Effective inline graphics protocol (`Sixel`, `Kitty`, or `None`) for this session.
pub fn use_graphics_protocol() -> crate::GraphicsProtocol {
    use_app().graphics
}

pub fn use_is_screen_reader_enabled() -> bool {
    use_app().screen_reader
}

mod animation;
pub use animation::{Animation, AnimationInterval, use_animation};

/// A single mounted app. Custom hosts deliver input, resizes and elapsed time explicitly.
pub struct Renderer<W: Write> {
    frames: frames::Frames,
    // Dropped before `dom` so component destructors observe the restored console even on implicit drop.
    console: console::Patch,
    pub dom: VirtualDom,
    pub tree: TerminalTree,
    pub frame: Frame,
    app: App,
    output: Output<W>,
    stdin: InputStream,
    input_decoder: streams::InputDecoder,
    stderr: Box<dyn Write>,
    box_refs: refs::Attached,
    flush: flush::Host,
    exit: exit::Host,
    root_slot: Option<sessions::RootSlot>,
    registration: Option<sessions::Registration>,
    suspend: suspend::Host,
}

impl<W: Write> Renderer<W> {
    /// Set either dimension to zero to detect it at mount. Explicit values take precedence.
    pub fn mount(dom: VirtualDom, writer: W, config: impl Into<FrameOptions>) -> io::Result<Self> {
        Self::mount_with_streams(dom, writer, InputStream::process(), io::stderr(), config)
    }

    /// Install the session's streams before the first render. Mount never blocks on
    /// input. The host can call [Self::read_input] or deliver decoded [Input] events.
    // [spec:dtui:req:ink.runtime.streams]
    pub fn mount_with_streams(
        dom: VirtualDom,
        writer: W,
        stdin: impl Into<InputStream>,
        stderr: impl Write + 'static,
        config: impl Into<FrameOptions>,
    ) -> io::Result<Self> {
        Self::mount_internal(dom, None, writer, stdin, stderr, config)
    }

    fn mount_internal(
        dom: VirtualDom,
        root_slot: Option<sessions::RootSlot>,
        writer: W,
        stdin: impl Into<InputStream>,
        stderr: impl Write + 'static,
        config: impl Into<FrameOptions>,
    ) -> io::Result<Self> {
        let mut config = config.into();
        let mut options = config.options;
        (options.columns, options.rows) =
            window::resolve(options.columns, options.rows, window::detect);
        let mut app = dom.in_scope(ScopeId::ROOT, || App::new(options));
        let flush = flush::Host::new();
        let suspend = suspend::Host::new();
        {
            let mut requests = app.requests.write();
            requests.flush = flush.queue();
            requests.suspend = suspend.queue();
        }
        dom.provide_root_context(app);
        let stdin = stdin.into().install(&dom);
        let tree = TerminalTree::default();
        let callback = config.callback.take();
        let frames = frames::Frames::new(config);
        let mut output = Output::new_for_streams(writer, options, stdin.is_tty(), frames.now())?;
        output.on_render = callback;
        let console = console::Patch::install(
            options,
            app.requests.peek().logs.clone(),
            Rc::downgrade(&dom.runtime()),
        );
        let mut renderer = Self {
            frames,
            console,
            dom,
            tree,
            app,
            frame: Frame::default(),
            output,
            stdin,
            input_decoder: streams::InputDecoder::default(),
            stderr: Box::new(stderr),
            box_refs: refs::Attached::default(),
            flush,
            exit: exit::Host::default(),
            root_slot,
            registration: None,
            suspend,
        };
        if !options.concurrent {
            renderer.mount_tree()?;
        }
        Ok(renderer)
    }

    pub fn set_stderr(&mut self, writer: impl Write + 'static) {
        self.stderr = Box::new(writer);
    }

    /// Explicit renders commit immediately, including updates queued within a frame period.
    pub fn render(&mut self) -> io::Result<()> {
        if self.exit.is_started() {
            return Ok(());
        }
        if !self.app.concurrent.peek().is_mounted() {
            return self.mount_tree();
        }
        self.update(Update::Flush)
    }

    // [spec:dtui:req:ink.runtime.frames]
    fn update(&mut self, request: Update) -> io::Result<()> {
        self.update_commit(request, false, false)
    }

    fn update_with_effects(&mut self, request: Update, drain_effects: bool) -> io::Result<()> {
        self.update_commit(request, drain_effects, false)
    }

    fn update_commit(
        &mut self,
        request: Update,
        drain_effects: bool,
        root_commit: bool,
    ) -> io::Result<()> {
        // A debug commit can produce an empty DOM diff. Idle timer polls must stay silent.
        let debug_commit = !self.is_suspended()
            && self.output.options.debug
            && request == Update::Scheduled
            && (root_commit
                || std::pin::pin!(self.dom.wait_for_work())
                    .poll(&mut Context::from_waker(Waker::noop()))
                    .is_ready());
        self.dom.render_immediate(&mut self.tree);
        if let Ok(mut concurrent) = self.app.concurrent.try_write() {
            concurrent.clear_rerender();
        }
        crate::input::finish_commit(&self.dom);
        if self.handle_root_error()? {
            return Ok(());
        }
        let mut resumed_now = false;
        if self.is_suspended() || self.suspend.has_active_callback() {
            if self.is_suspended() {
                self.app.requests.peek().logs.borrow_mut().clear();
            }
            if self.suspend.is_callback_done() {
                self.finish_async_suspend()?;
                resumed_now = true;
            } else if self.suspend.has_pending_resume() {
                self.finish_manual_resume()?;
                resumed_now = true;
            } else if self.is_suspended() {
                if !self.flush.is_unmounting() && !self.exited() && self.flush.has_waiters() {
                    self.release_flush_waiters();
                }
                return Ok(());
            }
        }
        let commit_request = if resumed_now {
            Update::Scheduled
        } else {
            request
        };
        let commit_debug = if resumed_now {
            false
        } else {
            debug_commit || root_commit
        };
        if !self.is_suspended() && self.suspend.has_pending_requests() {
            self.drain_suspend_requests()?;
            if self.is_suspended() {
                return Ok(());
            }
        }
        if (!self.flush.is_unmounting() && !self.exited() && self.flush.has_waiters())
            || self.suspend.has_pending_completions()
        {
            return self.settle_flush(commit_request, commit_debug, drain_effects, false);
        }
        self.deliver_and_draw(commit_request, commit_debug, false)?;
        Ok(())
    }

    fn deliver_and_draw(
        &mut self,
        request: Update,
        debug_commit: bool,
        settle_pending: bool,
    ) -> io::Result<bool> {
        self.deliver_and_draw_inner(request, debug_commit, settle_pending, true)
    }

    fn draw_after_resume(&mut self, request: Update, debug_commit: bool) -> io::Result<bool> {
        self.deliver_and_draw_inner(request, debug_commit, true, false)
    }

    fn deliver_and_draw_inner(
        &mut self,
        mut request: Update,
        debug_commit: bool,
        settle_pending: bool,
        sync_paste: bool,
    ) -> io::Result<bool> {
        if self.stdin.settle()? {
            self.input_decoder.reset();
        }
        let messages = self.app.requests.peek().logs.take();
        let cursor = self.app.cursor.write().commit(&self.dom);
        let logged = messages
            .iter()
            .any(|message| !matches!(message, writers::Message::Bytes { .. }));
        writers::Delivery::Live.send(&mut self.output, &mut self.stderr, messages)?;
        if sync_paste {
            self.output
                .set_paste(crate::input::paste_active(&self.dom))?;
            self.output
                .set_mouse(crate::input::mouse_active(&self.dom))?;
        }
        let dirty = self.tree.take_dirty();
        if dirty {
            self.output.base_frame = None;
        }
        let sel_dirty = self.app.take_selection_dirty();
        let selection_only = !dirty
            && !debug_commit
            && self.output.base_frame.is_some()
            && self.output.cursor == cursor
            && !logged
            && !self.output.has_static_output(&self.tree)
            && (sel_dirty || self.frames.pending);
        let changed = dirty || debug_commit || sel_dirty || self.output.cursor != cursor;
        if matches!(request, Update::Scheduled | Update::Concurrent)
            && (logged || (dirty && self.output.has_static_output(&self.tree)))
        {
            request = Update::Flush;
        }
        let should_draw = if settle_pending {
            let needs_draw =
                changed || self.frames.pending || logged || request != Update::Scheduled;
            if !needs_draw {
                false
            } else if request == Update::Resize {
                self.frames.ready(changed, Update::Resize)
            } else {
                self.frames.ready(true, Update::Flush)
            }
        } else {
            self.frames.ready(changed, request)
        };
        if should_draw {
            self.output.selection = self.app.active_selection();
            self.output.reuse_base_frame = selection_only;
            self.frame = self.output.draw(&self.tree, cursor)?;
            if !selection_only {
                self.app.sync_frame_cells(&self.frame);
            }
        } else if dirty && !self.output.options.interactive {
            self.frame = self
                .tree
                .try_layout(self.output.options.columns, usize::MAX)?;
            self.app.sync_frame_cells(&self.frame);
        } else {
            return Ok(false);
        }
        if selection_only {
            return Ok(true);
        }
        self.box_refs.commit(&self.tree, &self.frame);
        let metrics = self
            .frame
            .metrics
            .iter()
            .filter_map(|(&id, &bounds)| Some((self.tree[id].string("id")?.to_owned(), bounds)))
            .collect();
        if *self.app.metrics.peek() != metrics {
            self.app.metrics.set(metrics);
        }
        if !self.app.layout_effects.peek().is_empty() {
            string::LayoutEffects::flush(self.app.layout_effects, &self.dom);
        }
        Ok(true)
    }

    pub(super) fn dispatch_session_input(&mut self, input: Input) {
        let input = crate::input::resolve_event(&self.dom, input);
        if self.output.options.exit_on_ctrl_c && matches!(&input, Input::Key(k) if k.is_ctrl_c()) {
            self.app.exit_empty();
        } else if self.app.concurrent.peek().is_mounted() {
            dispatch_input(&mut self.dom, input);
        }
    }

    // [spec:dtui:req:ink.input.priority]
    pub fn input(&mut self, input: Input) -> io::Result<()> {
        self.input_batch(std::iter::once(input))
    }

    pub fn input_batch<I>(&mut self, inputs: I) -> io::Result<()>
    where
        I: IntoIterator<Item = Input>,
    {
        if self.exit.is_started() || self.is_suspended() {
            return Ok(());
        }
        let _priority = priority::enter(EventPriority::Discrete);
        let mut dispatched = false;
        for input in inputs {
            if self.exit.is_started() || self.is_suspended() {
                break;
            }
            self.dispatch_session_input(input);
            dispatched = true;
        }
        if !dispatched || !self.app.concurrent.peek().is_mounted() {
            return Ok(());
        }
        self.update_with_effects(Update::Scheduled, true)
    }

    /// A zero dimension indicates missing output information. The other axis stays authoritative.
    pub fn resize(&mut self, columns: usize, rows: usize) -> io::Result<()> {
        if self.exit.is_started() {
            return Ok(());
        }
        let (columns, rows) = window::resolve(columns, rows, window::detect);
        let mounted = self.app.concurrent.peek().is_mounted();
        if (columns, rows) == *self.app.size.peek() {
            return if mounted {
                self.update(Update::Scheduled)
            } else {
                Ok(())
            };
        }
        self.output.resize(columns, rows)?;
        self.app.size.set((columns, rows));
        let px = window::cell_pixel_size();
        if *self.app.cell_size.peek() != px {
            self.app.cell_size.set(px);
        }
        if mounted {
            self.update(Update::Resize)
        } else {
            Ok(())
        }
    }

    /// Elapsed time since mount when the next animation is due. None means there are no subscribers.
    pub fn next_animation_tick(&self) -> Option<Duration> {
        self.app.animations.read().next()
    }

    /// Elapsed time since mount when an automatic Kitty keyboard probe will expire.
    pub fn next_kitty_timeout(&self) -> Option<Duration> {
        self.output.next_kitty_timeout()
    }

    pub fn tick(&mut self, elapsed: Duration) -> io::Result<()> {
        if self.exit.is_started() {
            return self.try_finish_shutdown();
        }
        self.frames.advance(elapsed);
        self.output.expire_kitty_probe(elapsed);
        if !self.app.concurrent.peek().is_mounted() {
            self.mount_tree()?;
        }
        if !self.exited()
            && !self.is_suspended()
            && let Some(input) = self.input_decoder.flush_if_due(elapsed)
        {
            self.input(input)?;
        }
        if !self.is_suspended()
            && self.frames.due()
            && self
                .next_animation_tick()
                .is_some_and(|next| next <= elapsed)
        {
            self.update(Update::Scheduled)?;
        }
        self.app.animations.write().advance(elapsed);
        self.dom.process_events();
        if self.has_pending_concurrent_work() {
            self.step_concurrent()?;
        }
        self.update(Update::Scheduled)?;
        Ok(())
    }

    pub fn clear(&mut self) -> io::Result<()> {
        if self.exit.is_started() || self.is_suspended() {
            return Ok(());
        }
        self.output.clear()
    }

    pub fn exited(&self) -> bool {
        self.exit.is_started()
            || self
                .app
                .requests
                .try_read()
                .is_ok_and(|requests| requests.exit.is_some())
    }

    // [spec:dtui:req:ink.host.alternate]
    // [spec:dtui:req:ink.host.cleanup]
    pub fn unmount(mut self) -> io::Result<i32> {
        if self.exit.is_settled() {
            return self.exit.finish().into_code();
        }
        if !self.exit.is_started() {
            self.start_teardown();
        }
        self.complete_shutdown()?.into_code()
    }
}

pub fn run(app: fn() -> Element) -> io::Result<i32> {
    let options = Options::for_output(io::stdout().is_terminal());
    run_with_options(
        app,
        Options {
            columns: 0,
            rows: 0,
            ..options
        },
    )
}

// [spec:dtui:req:ink.host.cleanup]
pub fn run_with_options(app: fn() -> Element, config: impl Into<FrameOptions>) -> io::Result<i32> {
    let signals = cleanup::SignalGuard::install();
    let mut config = config.into();
    let options = &mut config.options;
    options.stdout_is_tty = io::stdout().is_terminal();
    let read_events = options.interactive && io::stdin().is_terminal();
    let period = options.frame_period();
    let mut renderer = Renderer::mount(VirtualDom::new(app), io::stdout(), config)?;
    let start = Instant::now();
    let mut last = start;
    if !read_events {
        renderer.drive_non_interactive(&signals, start, &mut last, period)?;
    } else {
        let mut queued_event: Option<Event> = None;
        while !renderer.exited() && !renderer.is_idle() && signals.pending().is_none() {
            if renderer.is_suspended() {
                if !renderer.has_dirty_dom() && !renderer.has_pending_suspend() {
                    std::thread::sleep(Duration::from_millis(5));
                }
                renderer.tick(start.elapsed())?;
                continue;
            }
            let dom_ready = renderer.has_dirty_dom();
            if renderer.exited() || signals.pending().is_some() {
                break;
            }
            let timeout = if dom_ready || queued_event.is_some() {
                Duration::ZERO
            } else {
                renderer.next_host_timeout(start, last, period)
            };
            let input_ready = if queued_event.is_some() {
                true
            } else {
                match event::poll(timeout) {
                    Ok(ready) => ready,
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(error) => return Err(error),
                }
            };
            if signals.pending().is_some() {
                break;
            }
            let elapsed = start.elapsed();
            if input_ready {
                renderer.app.animations.write().now = elapsed;
                let mut ev = match queued_event.take() {
                    Some(ev) => ev,
                    None => match event::read() {
                        Ok(ev) => ev,
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                        Err(error) => return Err(error),
                    },
                };
                if let Event::Mouse(ref mut mouse) = ev
                    && matches!(mouse.kind, MouseEventKind::Drag(_) | MouseEventKind::Moved)
                {
                    while event::poll(Duration::ZERO).unwrap_or(false) {
                        match event::read() {
                            Ok(Event::Mouse(next)) if next.kind == mouse.kind => *mouse = next,
                            Ok(other) => {
                                queued_event = Some(other);
                                break;
                            }
                            Err(_) => break,
                        }
                    }
                }
                match ev {
                    Event::Resize(w, h) => {
                        let (columns, rows) = window::output_size().unwrap_or((w.into(), h.into()));
                        renderer.resize(columns, rows)?;
                    }
                    Event::Paste(s) => renderer.input(Input::Paste(s))?,
                    Event::Mouse(event) if scroll_batch::is_scroll(event.kind) => {
                        let batch = scroll_batch::drain_scroll_burst(event, &mut queued_event);
                        renderer.input_batch(batch)?;
                    }
                    Event::Mouse(event) => renderer.input(Input::Mouse(translate_mouse(event)))?,
                    Event::Key(event) => {
                        let kitty = renderer.output.kitty_active();
                        renderer.input(Input::Key(translate(event, kitty)))?;
                    }
                    _ => {}
                }
                if renderer.frames.due() && !renderer.exited() {
                    last = Instant::now();
                    renderer.tick(start.elapsed())?;
                }
            } else if dom_ready
                || last.elapsed() >= period
                || renderer.frames.due()
                || renderer.has_pending_flush()
                || renderer.has_pending_suspend()
                || renderer
                    .next_animation_tick()
                    .is_some_and(|next| next <= elapsed)
                || renderer
                    .next_kitty_timeout()
                    .is_some_and(|next| next <= elapsed)
            {
                last = Instant::now();
                renderer.tick(elapsed)?;
            } else if renderer.has_pending_concurrent_work() {
                renderer.step_concurrent()?;
            }
        }
    }
    let result = renderer.unmount();
    let received = signals.take();
    drop(signals);
    if let Some(sig) = received {
        cleanup::reraise(sig);
    }
    result
}

fn translate_mouse(event: MouseEvent) -> Mouse {
    let map_button = |button| match button {
        CtMouseButton::Left => MouseButton::Left,
        CtMouseButton::Right => MouseButton::Right,
        CtMouseButton::Middle => MouseButton::Middle,
    };
    let kind = match event.kind {
        MouseEventKind::Down(button) => MouseKind::Down(map_button(button)),
        MouseEventKind::Up(button) => MouseKind::Up(map_button(button)),
        MouseEventKind::Drag(button) => MouseKind::Drag(map_button(button)),
        MouseEventKind::Moved => MouseKind::Moved,
        MouseEventKind::ScrollUp => MouseKind::ScrollUp,
        MouseEventKind::ScrollDown => MouseKind::ScrollDown,
        MouseEventKind::ScrollLeft => MouseKind::ScrollLeft,
        MouseEventKind::ScrollRight => MouseKind::ScrollRight,
    };
    let m = event.modifiers;
    Mouse {
        kind,
        x: usize::from(event.column),
        y: usize::from(event.row),
        shift: m.contains(KeyModifiers::SHIFT),
        ctrl: m.contains(KeyModifiers::CONTROL),
        meta: m.intersects(KeyModifiers::META | KeyModifiers::ALT),
    }
}

// [spec:dtui:req:ink.input.keys]
fn translate(event: KeyEvent, kitty_keyboard: bool) -> Key {
    use event::KeyCode as K;
    let (code, input) = match event.code {
        K::Char(c) => (KeyCode::Char(c), c.to_string()),
        K::F(n) => (KeyCode::Function(n), String::new()),
        K::Enter => (KeyCode::Enter, "\r".to_owned()),
        K::Esc => (KeyCode::Escape, String::new()),
        K::Tab | K::BackTab => (KeyCode::Tab, String::new()),
        K::Backspace => (KeyCode::Backspace, String::new()),
        K::Delete => (KeyCode::Delete, String::new()),
        K::Insert => (KeyCode::Insert, String::new()),
        K::Up => (KeyCode::Up, String::new()),
        K::Down => (KeyCode::Down, String::new()),
        K::Left => (KeyCode::Left, String::new()),
        K::Right => (KeyCode::Right, String::new()),
        K::PageUp => (KeyCode::PageUp, String::new()),
        K::PageDown => (KeyCode::PageDown, String::new()),
        K::Home => (KeyCode::Home, String::new()),
        K::End => (KeyCode::End, String::new()),
        K::KeypadBegin => (KeyCode::Clear, String::new()),
        K::Null
        | K::CapsLock
        | K::ScrollLock
        | K::NumLock
        | K::PrintScreen
        | K::Pause
        | K::Menu
        | K::Media(_)
        | K::Modifier(_) => (KeyCode::Null, String::new()),
    };
    let kind = match event.kind {
        KeyEventKind::Press => KeyKind::Press,
        KeyEventKind::Repeat => KeyKind::Repeat,
        KeyEventKind::Release => KeyKind::Release,
    };
    let m = event.modifiers;
    let shift = event.code == K::BackTab
        || m.contains(KeyModifiers::SHIFT)
        || (!kitty_keyboard && matches!(event.code, K::Char(c) if c.is_ascii_uppercase()));
    Key {
        code,
        kind,
        event_type: (kitty_keyboard || kind != KeyKind::Press).then_some(kind),
        input,
        shifted_key: None,
        base_layout_key: None,
        shift,
        ctrl: m.contains(KeyModifiers::CONTROL),
        meta: m.intersects(KeyModifiers::META | KeyModifiers::ALT),
        super_key: m.contains(KeyModifiers::SUPER),
        hyper: m.contains(KeyModifiers::HYPER),
        caps_lock: event.state.contains(KeyEventState::CAPS_LOCK),
        num_lock: event.state.contains(KeyEventState::NUM_LOCK),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{MediaKeyCode, ModifierKeyCode};

    // [spec:dtui:req:ink.input.keys/test]
    #[test]
    fn translate_preserves_functional_keys_and_phases() -> Result<(), String> {
        struct Summary {
            single: Vec<String>,
            functional_ok: bool,
        }

        fn format_key(k: Key) -> String {
            format!(
                "{:?}|{:?}|{}|{}|{:?}|{:?}",
                k.code, k.input, k.shift, k.ctrl, k.kind, k.event_type
            )
        }

        fn exercise() -> Summary {
            let mut release = KeyEvent::new(event::KeyCode::Delete, KeyModifiers::NONE);
            release.kind = KeyEventKind::Release;
            let entries = [
                (
                    KeyEvent::new(event::KeyCode::Char('A'), KeyModifiers::NONE),
                    false,
                ),
                (
                    KeyEvent::new(event::KeyCode::Char('A'), KeyModifiers::NONE),
                    true,
                ),
                (
                    KeyEvent::new(event::KeyCode::Char(' '), KeyModifiers::CONTROL),
                    false,
                ),
                (
                    KeyEvent::new(event::KeyCode::KeypadBegin, KeyModifiers::NONE),
                    false,
                ),
                (release, false),
            ];
            let single = entries
                .into_iter()
                .map(|(ev, kitty)| format_key(translate(ev, kitty)))
                .collect();
            let functional_ok = [
                event::KeyCode::Null,
                event::KeyCode::CapsLock,
                event::KeyCode::Media(MediaKeyCode::Play),
                event::KeyCode::Modifier(ModifierKeyCode::LeftShift),
            ]
            .into_iter()
            .map(|code| translate(KeyEvent::new(code, KeyModifiers::NONE), true))
            .all(|k| {
                k.code == KeyCode::Null
                    && k.input.is_empty()
                    && k.event_type == Some(KeyKind::Press)
            });
            Summary {
                single,
                functional_ok,
            }
        }

        fn verify(
            Summary {
                single,
                functional_ok,
            }: Summary,
        ) -> Result<(), String> {
            let expected = [
                "Char('A')|\"A\"|true|false|Press|None",
                "Char('A')|\"A\"|false|false|Press|Some(Press)",
                "Char(' ')|\" \"|false|true|Press|None",
                "Clear|\"\"|false|false|Press|None",
                "Delete|\"\"|false|false|Release|Some(Release)",
            ];
            if !functional_ok {
                return Err("functional key translation failed".into());
            }
            if single != expected {
                return Err(format!("got {single:?}, want {expected:?}"));
            }
            Ok(())
        }

        let observed = exercise();
        verify(observed)
    }
}
