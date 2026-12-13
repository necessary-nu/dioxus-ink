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
    collections::BTreeMap,
    io::{self, IsTerminal, Write},
    time::{Duration, Instant},
};

#[derive(Default)]
struct Requests {
    cursor: Option<(usize, usize)>,
    logs: Vec<(bool, String)>,
    exit: Option<io::Result<i32>>,
}

#[derive(Clone, Copy)]
pub struct App {
    requests: CopyValue<Requests>,
    size: Signal<(usize, usize)>,
    metrics: Signal<BTreeMap<String, Metrics>>,
    elapsed: Signal<Duration>,
    screen_reader: bool,
}

impl App {
    pub(crate) fn new(options: Options) -> Self {
        Self {
            requests: CopyValue::new_in_scope(Requests::default(), ScopeId::ROOT),
            size: Signal::new_in_scope((options.columns, options.rows), ScopeId::ROOT),
            metrics: Signal::new_in_scope(BTreeMap::new(), ScopeId::ROOT),
            elapsed: Signal::new_in_scope(Duration::ZERO, ScopeId::ROOT),
            screen_reader: options.screen_reader,
        }
    }

    pub fn exit(mut self, result: io::Result<i32>) {
        self.requests.write().exit.get_or_insert(result);
    }

    pub fn log(mut self, message: impl Into<String>) {
        self.requests.write().logs.push((false, message.into()));
    }

    pub fn log_error(mut self, message: impl Into<String>) {
        self.requests.write().logs.push((true, message.into()));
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

pub fn use_box_metrics(id: &str) -> Option<Metrics> {
    use_app().metrics.read().get(id).copied()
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

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Animation {
    pub frame: u64,
    pub time: Duration,
    pub delta: Duration,
}

pub fn use_animation(interval: Duration, active: bool) -> Animation {
    let elapsed = use_app().elapsed;
    let mut clock = use_hook(|| CopyValue::new(None::<(Duration, Animation)>));
    if !active {
        clock.set(None);
        return Animation::default();
    }
    let now = elapsed();
    let mut state = clock.write();
    let (start, animation) = state.get_or_insert((now, Animation::default()));
    let time = now.saturating_sub(*start);
    let frame = (time.as_nanos() / interval.as_nanos().max(1)) as u64;
    if frame != animation.frame {
        *animation = Animation {
            frame,
            time,
            delta: time.saturating_sub(animation.time),
        };
    }
    *animation
}

/// A single mounted app. Custom hosts deliver input, resizes and elapsed time explicitly.
pub struct Renderer<W: Write> {
    pub dom: VirtualDom,
    pub tree: TerminalTree,
    pub frame: Frame,
    app: App,
    output: Output<W>,
    stderr: Box<dyn Write>,
}

impl<W: Write> Renderer<W> {
    pub fn mount(mut dom: VirtualDom, writer: W, options: Options) -> io::Result<Self> {
        let app = dom.in_scope(ScopeId::ROOT, || App::new(options));
        dom.provide_root_context(app);
        let mut tree = TerminalTree::default();
        dom.rebuild(&mut tree);
        let mut renderer = Self {
            dom,
            tree,
            app,
            frame: Frame::default(),
            output: Output::new(writer, options)?,
            stderr: Box::new(io::stderr()),
        };
        renderer.render()?;
        Ok(renderer)
    }

    pub fn set_stderr(&mut self, writer: impl Write + 'static) {
        self.stderr = Box::new(writer);
    }

    pub fn render(&mut self) -> io::Result<()> {
        self.dom.render_immediate(&mut self.tree);
        let mut requests = self.app.requests.write();
        for (error, message) in requests.logs.drain(..) {
            if error {
                self.output.clear()?;
                writeln!(self.stderr, "{message}")?;
                self.stderr.flush()?;
            } else {
                self.output.log(&message)?;
            }
        }
        let cursor = requests.cursor;
        drop(requests);
        self.output
            .set_paste(crate::input::paste_active(&self.dom))?;
        self.frame = self.output.draw(&self.tree, cursor)?;
        let metrics = self
            .frame
            .metrics
            .iter()
            .filter_map(|(&id, &bounds)| Some((self.tree[id].string("id")?.to_owned(), bounds)))
            .collect();
        if *self.app.metrics.peek() != metrics {
            self.app.metrics.set(metrics);
        }
        Ok(())
    }

    pub fn input(&mut self, input: Input) -> io::Result<()> {
        if self.output.options.exit_on_ctrl_c
            && matches!(&input,Input::Key(k) if k.ctrl && k.code == KeyCode::Char('c') && k.kind != KeyKind::Release)
        {
            self.app.exit(Ok(0));
        } else {
            dispatch_input(&mut self.dom, input);
        }
        self.render()
    }

    pub fn resize(&mut self, columns: usize, rows: usize) -> io::Result<()> {
        self.output.resize(columns, rows)?;
        self.app.size.set((columns, rows));
        self.render()
    }

    pub fn tick(&mut self, elapsed: Duration) -> io::Result<()> {
        self.app.elapsed.set(elapsed);
        self.render()
    }

    pub fn clear(&mut self) -> io::Result<()> {
        self.output.clear()
    }

    pub fn suspend<T>(&mut self, action: impl FnOnce() -> T) -> io::Result<T> {
        self.output.suspend()?;
        let result = action();
        self.output.resume()?;
        self.render()?;
        Ok(result)
    }

    pub fn exited(&self) -> bool {
        self.app.requests.read().exit.is_some()
    }

    pub fn unmount(mut self) -> io::Result<i32> {
        self.output.finish()?;
        self.app.requests.write().exit.take().unwrap_or(Ok(0))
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
    let interactive = io::stdin().is_terminal() && io::stdout().is_terminal();
    let (columns, rows) = if interactive {
        terminal::size()?
    } else {
        (80, 24)
    };
    run_with_options(
        app,
        Options {
            interactive,
            columns: columns.into(),
            rows: rows.into(),
            ..Default::default()
        },
    )
}

pub fn run_with_options(app: fn() -> Element, mut options: Options) -> io::Result<i32> {
    let raw = options.interactive && !terminal::is_raw_mode_enabled()?;
    if raw {
        terminal::enable_raw_mode()?;
    }
    let _guard = RawMode(raw);
    if options.interactive && options.kitty_keyboard {
        options.kitty_keyboard = terminal::supports_keyboard_enhancement().unwrap_or(false);
    }
    let mut renderer = Renderer::mount(VirtualDom::new(app), io::stdout(), options)?;
    let period = Duration::from_secs_f64(1. / f64::from(options.max_fps.clamp(1, 1000)));
    let start = Instant::now();
    let mut last = start;
    while options.interactive && !renderer.exited() {
        if event::poll(period.saturating_sub(last.elapsed()))? {
            match event::read()? {
                Event::Resize(w, h) => renderer.resize(w.into(), h.into())?,
                Event::Paste(s) => renderer.input(Input::Paste(s))?,
                Event::Key(event) => {
                    if let Some(key) = translate(event) {
                        renderer.input(Input::Key(key))?;
                    }
                }
                _ => {}
            }
        }
        if last.elapsed() >= period {
            last = Instant::now();
            renderer.tick(start.elapsed())?;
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
