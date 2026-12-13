use dioxus_ink::prelude::*;
use std::{
    cell::RefCell,
    io::{self, Write},
    rc::Rc,
};

#[derive(Clone, Default)]
struct State {
    static_key: &'static str,
    items: Vec<&'static str>,
    lines: Vec<&'static str>,
    cursor: Option<(usize, usize)>,
}

#[derive(Clone)]
struct Shared(Rc<RefCell<State>>);

#[component]
fn StaticList(items: Vec<&'static str>) -> Element {
    use_static_items(&items, |item, _| rsx! { text { "{item}" } })
}

fn scene() -> Element {
    let state = consume_context::<Shared>();
    let mut rev = use_signal(|| 0usize);
    use_input(true, move |_| rev += 1);
    let _ = rev();
    let current = state.0.borrow().clone();
    use_cursor(current.cursor);
    rsx! {
        column {
            if !current.static_key.is_empty() {
                StaticList { key: "{current.static_key}", items: current.items }
            }
            for (index, line) in current.lines.iter().enumerate() {
                text { key: "{index}", "{line}" }
            }
        }
    }
}

fn make_options(rows: usize, alternate_screen: bool, incremental: bool) -> Options {
    Options {
        columns: 20,
        rows,
        interactive: true,
        stdout_is_tty: true,
        alternate_screen,
        incremental,
        screen_reader: false,
        max_fps: 1000,
        ..Options::default()
    }
}

struct Session {
    state: Shared,
    renderer: Option<Renderer<io::Stdout>>,
}

impl Session {
    fn start(
        rows: usize,
        alternate_screen: bool,
        incremental: bool,
        initial: State,
    ) -> io::Result<Self> {
        let state = Shared(Rc::new(RefCell::new(initial)));
        let dom = VirtualDom::new(scene);
        dom.provide_root_context(state.clone());
        let renderer = Renderer::mount(
            dom,
            io::stdout(),
            make_options(rows, alternate_screen, incremental),
        )?;
        Self::mark()?;
        Ok(Self {
            state,
            renderer: Some(renderer),
        })
    }

    fn mark() -> io::Result<()> {
        io::stdout().write_all(&[0])?;
        io::stdout().flush()
    }

    fn update(&mut self, next: State) -> io::Result<()> {
        *self.state.0.borrow_mut() = next;
        let renderer = self.renderer.as_mut().unwrap();
        renderer.input(Input::Key(Key::press(KeyCode::Char('u'))))?;
        renderer.wait_until_render_flush()?;
        Self::mark()
    }

    fn resize(&mut self, columns: usize, rows: usize) -> io::Result<()> {
        self.renderer.as_mut().unwrap().resize(columns, rows)?;
        Self::mark()
    }

    fn clear(&mut self) -> io::Result<()> {
        self.renderer.as_mut().unwrap().clear()?;
        Self::mark()
    }

    fn finish(mut self) -> io::Result<()> {
        self.renderer.take().unwrap().unmount()?;
        io::stdout().flush()
    }
}

fn separate() -> io::Result<()> {
    io::stdout().write_all(&[1])?;
    io::stdout().flush()
}

pub(super) fn run() -> io::Result<()> {
    {
        let mut session = Session::start(
            5,
            false,
            false,
            State {
                static_key: "a",
                items: vec!["st0"],
                lines: vec!["a0", "a1"],
                cursor: None,
            },
        )?;
        session.update(State {
            static_key: "a",
            items: vec!["st0", "st1"],
            lines: vec!["e0", "e1", "e2", "e3", "e4"],
            cursor: None,
        })?;
        session.update(State {
            static_key: "a",
            items: vec!["st0", "st1"],
            lines: vec!["u0", "u1", "u2", "u3", "u4"],
            cursor: None,
        })?;
        session.update(State {
            static_key: "a",
            items: vec!["st0", "st1"],
            lines: vec!["o0", "o1", "o2", "o3", "o4", "o5", "o6"],
            cursor: None,
        })?;
        session.update(State {
            static_key: "a",
            items: vec!["st0", "st1"],
            lines: vec!["s0", "s1"],
            cursor: None,
        })?;
        session.finish()?;
    }

    separate()?;
    {
        let mut session = Session::start(
            4,
            false,
            true,
            State {
                static_key: "",
                items: vec![],
                lines: vec!["a0", "a1", "a2", "a3"],
                cursor: Some((2, 1)),
            },
        )?;
        session.update(State {
            static_key: "",
            items: vec![],
            lines: vec!["a0", "a1*", "a2", "a3"],
            cursor: Some((2, 1)),
        })?;
        session.update(State {
            static_key: "",
            items: vec![],
            lines: vec!["a0", "a1*", "a2", "a3", "a4", "a5"],
            cursor: None,
        })?;
        session.update(State {
            static_key: "",
            items: vec![],
            lines: vec!["s0", "s1"],
            cursor: Some((1, 0)),
        })?;
        session.update(State {
            static_key: "",
            items: vec![],
            lines: vec!["f0", "f1", "f2", "f3"],
            cursor: Some((1, 2)),
        })?;
        session.finish()?;
    }

    separate()?;
    {
        let mut session = Session::start(
            6,
            false,
            false,
            State {
                static_key: "",
                items: vec![],
                lines: vec!["r0", "r1", "r2", "r3"],
                cursor: Some((1, 1)),
            },
        )?;
        session.resize(20, 3)?;
        session.resize(20, 5)?;
        session.finish()?;
    }

    separate()?;
    {
        let mut session = Session::start(
            6,
            false,
            false,
            State {
                static_key: "",
                items: vec![],
                lines: vec!["r0", "r1", "r2", "r3"],
                cursor: None,
            },
        )?;
        session.resize(20, 4)?;
        session.resize(20, 3)?;
        session.finish()?;
    }

    separate()?;
    {
        let mut session = Session::start(
            5,
            true,
            false,
            State {
                static_key: "a",
                items: vec!["st0"],
                lines: vec!["a0", "a1"],
                cursor: Some((1, 0)),
            },
        )?;
        session.update(State {
            static_key: "a",
            items: vec!["st0", "st1"],
            lines: vec!["e0", "e1", "e2", "e3", "e4"],
            cursor: Some((2, 1)),
        })?;
        session.update(State {
            static_key: "a",
            items: vec!["st0", "st1"],
            lines: vec!["o0", "o1", "o2", "o3", "o4", "o5"],
            cursor: None,
        })?;
        session.update(State {
            static_key: "a",
            items: vec!["st0", "st1"],
            lines: vec!["s0", "s1"],
            cursor: None,
        })?;
        session.update(State {
            static_key: "a",
            items: vec!["st0", "st1"],
            lines: vec!["r0", "r1", "r2", "r3"],
            cursor: None,
        })?;
        session.resize(20, 4)?;
        session.resize(20, 6)?;
        session.finish()?;
    }

    separate()?;
    {
        let mut session = Session::start(
            4,
            true,
            false,
            State {
                static_key: "a",
                items: vec!["old0"],
                lines: vec!["a0"],
                cursor: None,
            },
        )?;
        session.update(State {
            static_key: "b",
            items: vec!["new0"],
            lines: vec!["e0", "e1", "e2", "e3"],
            cursor: None,
        })?;
        session.update(State {
            static_key: "b",
            items: vec!["new0"],
            lines: vec!["s0"],
            cursor: None,
        })?;
        session.finish()?;
    }

    separate()?;
    {
        let mut session = Session::start(
            4,
            false,
            false,
            State {
                static_key: "",
                items: vec![],
                lines: vec!["c0", "c1", "c2", "c3"],
                cursor: None,
            },
        )?;
        session.clear()?;
        session.finish()?;
    }

    Ok(())
}
