mod concurrent;

mod flush;
mod frames;
mod raw;
mod refs;
mod scheduler;
mod streams;
mod window;
mod writers;

pub use concurrent::{Transition, start_transition, use_deferred_value, use_transition};
pub use flush::RenderFlush;
pub(crate) use writers::Channel;
pub use writers::{OutputStream, use_stderr, use_stdout};

pub use frames::FrameOptions;
use frames::Update;
pub use raw::{InputStream, Stdin, use_stdin, use_stdin_data};
pub use refs::{
    BoxMetrics, BoxMetricsTarget, BoxRef, measure_element, use_box_metrics, use_box_ref,
};

use crate::{
    Frame, Metrics,
    input::{Input, Key, KeyCode, KeyKind, dispatch_input},
    output::{Options, Output},
    tree::TerminalTree,
};
use crossterm::{
    event::{self, Event, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers},
    terminal,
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
    cursor: Option<(usize, usize)>,
    logs: Rc<RefCell<Vec<writers::Message>>>,
    exit: Option<io::Result<i32>>,
    flush: flush::Queue,
}

#[derive(Clone, Copy)]
pub struct App {
    requests: CopyValue<Requests>,
    size: Signal<(usize, usize)>,
    metrics: Signal<BTreeMap<String, Metrics>>,
    animations: CopyValue<scheduler::Scheduler>,
    concurrent: CopyValue<concurrent::Concurrent>,
    pub(crate) screen_reader: bool,
}

impl App {
    pub(crate) fn new(options: Options) -> Self {
        Self {
            requests: CopyValue::new_in_scope(Requests::default(), ScopeId::ROOT),
            size: Signal::new_in_scope((options.columns, options.rows), ScopeId::ROOT),
            metrics: Signal::new_in_scope(BTreeMap::new(), ScopeId::ROOT),
            animations: CopyValue::new_in_scope(
                scheduler::Scheduler::new(options.render_throttle()),
                ScopeId::ROOT,
            ),
            concurrent: CopyValue::new_in_scope(concurrent::Concurrent::default(), ScopeId::ROOT),
            screen_reader: options.screen_reader,
        }
    }

    pub fn exit(mut self, result: io::Result<i32>) {
        self.requests.write().exit.get_or_insert(result);
    }

    pub fn log(self, message: impl Into<String>) {
        self.enqueue(writers::Message::Log(message.into()));
    }

    pub fn log_error(self, message: impl Into<String>) {
        self.enqueue(writers::Message::Error(message.into()));
    }

    fn enqueue(self, message: writers::Message) {
        if let Ok(requests) = self.requests.try_read() {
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

pub fn use_is_screen_reader_enabled() -> bool {
    use_app().screen_reader
}

pub fn use_cursor(position: Option<(usize, usize)>) {
    let mut requests = use_app().requests;
    requests.write().cursor = position;
    use_drop(move || {
        if let Ok(mut state) = requests.try_write() {
            state.cursor = None;
        }
    });
}

mod animation;
pub use animation::{Animation, AnimationInterval, use_animation};

/// A single mounted app. Custom hosts deliver input, resizes and elapsed time explicitly.
pub struct Renderer<W: Write> {
    frames: frames::Frames,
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
        let mut config = config.into();
        let mut options = config.options;
        (options.columns, options.rows) =
            window::resolve(options.columns, options.rows, window::detect);
        let mut app = dom.in_scope(ScopeId::ROOT, || App::new(options));
        let flush = flush::Host::new();
        app.requests.write().flush = flush.queue();
        dom.provide_root_context(app);
        let stdin = stdin.into().install(&dom);
        let tree = TerminalTree::default();
        let mut output = Output::new(writer, options)?;
        output.on_render = config.callback.take();
        let mut renderer = Self {
            frames: frames::Frames::new(config),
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
        if !self.app.concurrent.peek().is_mounted() {
            return self.mount_tree();
        }
        self.update(Update::Flush)
    }

    // [spec:dtui:req:ink.runtime.frames]
    fn update(&mut self, request: Update) -> io::Result<()> {
        self.update_with_effects(request, false)
    }

    fn update_with_effects(&mut self, request: Update, drain_effects: bool) -> io::Result<()> {
        // A debug commit can produce an empty DOM diff. Idle timer polls must stay silent.
        let debug_commit = self.output.options.debug
            && request == Update::Scheduled
            && std::pin::pin!(self.dom.wait_for_work())
                .poll(&mut Context::from_waker(Waker::noop()))
                .is_ready();
        self.dom.render_immediate(&mut self.tree);
        crate::input::finish_focus_commit(&self.dom);
        if self.flush.has_waiters() {
            return self.settle_flush(request, debug_commit, drain_effects, false);
        }
        self.deliver_and_draw(request, debug_commit, false)?;
        Ok(())
    }

    fn deliver_and_draw(
        &mut self,
        mut request: Update,
        debug_commit: bool,
        settle_pending: bool,
    ) -> io::Result<bool> {
        self.stdin.settle()?;
        let requests = self.app.requests.peek();
        let messages = requests.logs.take();
        let cursor = requests.cursor;
        drop(requests);
        let logged = messages.iter().any(|message| {
            !self.output.options.debug || !matches!(message, writers::Message::Bytes { .. })
        });
        writers::Delivery::Live.send(&mut self.output, &mut self.stderr, messages)?;
        self.output
            .set_paste(crate::input::paste_active(&self.dom))?;
        let dirty = self.tree.take_dirty();
        let changed = dirty || debug_commit || self.output.cursor != cursor;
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
            self.frame = self.output.draw(&self.tree, cursor)?;
        } else if dirty && !self.output.options.interactive {
            self.frame = self
                .tree
                .try_layout(self.output.options.columns, usize::MAX)?;
        } else {
            return Ok(false);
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
        Ok(true)
    }

    pub fn input(&mut self, input: Input) -> io::Result<()> {
        if self.output.options.exit_on_ctrl_c
            && matches!(&input,Input::Key(k) if k.ctrl && k.code == KeyCode::Char('c') && k.kind != KeyKind::Release)
        {
            self.app.exit(Ok(0));
        } else if self.app.concurrent.peek().is_mounted() {
            dispatch_input(&mut self.dom, input);
        }
        if !self.app.concurrent.peek().is_mounted() {
            return Ok(());
        }
        self.update_with_effects(Update::Scheduled, true)
    }

    /// A zero dimension indicates missing output information. The other axis stays authoritative.
    pub fn resize(&mut self, columns: usize, rows: usize) -> io::Result<()> {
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

    pub fn tick(&mut self, elapsed: Duration) -> io::Result<()> {
        self.frames.advance(elapsed);
        if !self.app.concurrent.peek().is_mounted() {
            self.mount_tree()?;
        }
        if !self.exited()
            && let Some(input) = self.input_decoder.flush_if_due(elapsed)
        {
            self.input(input)?;
        }
        if self.frames.due()
            && self
                .next_animation_tick()
                .is_some_and(|next| next <= elapsed)
        {
            self.update(Update::Scheduled)?;
        }
        self.app.animations.write().advance(elapsed);
        self.update(Update::Scheduled)?;
        if self.has_pending_concurrent_work() {
            self.step_concurrent()?;
        }
        Ok(())
    }

    pub fn clear(&mut self) -> io::Result<()> {
        self.output.clear()
    }

    pub fn suspend<T>(&mut self, action: impl FnOnce() -> T) -> io::Result<T> {
        self.input_decoder.reset();
        self.output.suspend()?;
        let result = action();
        self.output.resume()?;
        self.render()?;
        Ok(result)
    }

    pub fn exited(&self) -> bool {
        self.app.requests.read().exit.is_some()
    }

    // [spec:dtui:req:ink.host.alternate]
    pub fn unmount(mut self) -> io::Result<i32> {
        let logs = self.app.requests.peek().logs.clone();
        let mounted = self.app.concurrent.peek().is_mounted();
        if mounted
            && (self.output.options.debug || self.frames.pending || !logs.borrow().is_empty())
        {
            self.render()?;
        }
        let exit = self.app.requests.write().exit.take();
        // Keep the alternate buffer active while component destructors use the streams.
        drop(self.dom);
        writers::Delivery::Cleanup.send(&mut self.output, &mut self.stderr, logs.take())?;
        self.stdin.close()?;
        self.output.finish()?;
        self.flush.close();
        exit.unwrap_or(Ok(0))
    }
}

struct RawMode(bool);

impl Drop for RawMode {
    fn drop(&mut self) {
        if self.0 {
            let _ = terminal::disable_raw_mode();
        }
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

pub fn run_with_options(app: fn() -> Element, config: impl Into<FrameOptions>) -> io::Result<i32> {
    let mut config = config.into();
    let options = &mut config.options;
    options.stdout_is_tty = io::stdout().is_terminal();
    let read_events = options.interactive && io::stdin().is_terminal();
    let raw = read_events && !terminal::is_raw_mode_enabled()?;
    if raw {
        terminal::enable_raw_mode()?;
    }
    let _guard = RawMode(raw);
    options.kitty_keyboard = options.kitty_keyboard
        && read_events
        && options.stdout_is_tty
        && terminal::supports_keyboard_enhancement().unwrap_or(false);
    let period = options.frame_period();
    let mut renderer = Renderer::mount(VirtualDom::new(app), io::stdout(), config)?;
    if !read_events {
        renderer.flush_concurrent()?;
    }
    let start = Instant::now();
    let mut last = start;
    while read_events && !renderer.exited() {
        let mut timeout = if renderer.has_pending_flush() {
            Duration::ZERO
        } else {
            renderer.frames.wait(period.saturating_sub(last.elapsed()))
        };
        if let Some(next) = renderer.next_animation_tick() {
            timeout = timeout.min(next.saturating_sub(start.elapsed()));
        }
        if renderer.has_pending_concurrent_work() {
            timeout = Duration::ZERO;
        }
        let input_ready = event::poll(timeout)?;
        let elapsed = start.elapsed();
        if input_ready {
            renderer.app.animations.write().now = elapsed;
            match event::read()? {
                Event::Resize(w, h) => {
                    let (columns, rows) = window::output_size().unwrap_or((w.into(), h.into()));
                    renderer.resize(columns, rows)?;
                }
                Event::Paste(s) => renderer.input(Input::Paste(s))?,
                Event::Key(event) => {
                    if let Some(key) = translate(event) {
                        renderer.input(Input::Key(key))?;
                    }
                }
                _ => {}
            }
        } else if last.elapsed() >= period
            || renderer.frames.due()
            || renderer.has_pending_flush()
            || renderer
                .next_animation_tick()
                .is_some_and(|next| next <= elapsed)
        {
            last = Instant::now();
            renderer.tick(elapsed)?;
        } else if renderer.has_pending_concurrent_work() {
            renderer.step_concurrent()?;
        }
    }
    renderer.unmount()
}

fn translate(event: KeyEvent) -> Option<Key> {
    use event::KeyCode as K;
    let code = match event.code {
        K::Char(c) => KeyCode::Char(c),
        K::F(n) => KeyCode::Function(n),
        K::Enter => KeyCode::Enter,
        K::Esc => KeyCode::Escape,
        K::Tab | K::BackTab => KeyCode::Tab,
        K::Backspace => KeyCode::Backspace,
        K::Delete => KeyCode::Delete,
        K::Insert => KeyCode::Insert,
        K::Up => KeyCode::Up,
        K::Down => KeyCode::Down,
        K::Left => KeyCode::Left,
        K::Right => KeyCode::Right,
        K::PageUp => KeyCode::PageUp,
        K::PageDown => KeyCode::PageDown,
        K::Home => KeyCode::Home,
        K::End => KeyCode::End,
        _ => return None,
    };
    let m = event.modifiers;
    Some(Key {
        code,
        kind: match event.kind {
            KeyEventKind::Press => KeyKind::Press,
            KeyEventKind::Repeat => KeyKind::Repeat,
            KeyEventKind::Release => KeyKind::Release,
        },
        shift: event.code == K::BackTab || m.contains(KeyModifiers::SHIFT),
        ctrl: m.contains(KeyModifiers::CONTROL),
        meta: m.intersects(KeyModifiers::META | KeyModifiers::ALT),
        super_key: m.contains(KeyModifiers::SUPER),
        hyper: m.contains(KeyModifiers::HYPER),
        caps_lock: event.state.contains(KeyEventState::CAPS_LOCK),
        num_lock: event.state.contains(KeyEventState::NUM_LOCK),
    })
}
