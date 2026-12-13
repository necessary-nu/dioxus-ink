use dioxus_ink::{prelude::*, runtime::FrameOptions};
use std::{
    cell::{Cell, RefCell},
    io::{self, Write},
    rc::Rc,
    time::Duration,
};

#[derive(Clone, Default)]
struct State {
    items: Vec<&'static str>,
    lines: Vec<&'static str>,
    cursor: Option<(usize, usize)>,
    version: usize,
}

#[derive(Clone)]
struct Shared {
    state: Rc<RefCell<State>>,
    stdout: Rc<Cell<Option<OutputStream>>>,
}

#[component]
fn StaticList(items: Vec<&'static str>) -> Element {
    use_static_items(&items, |item, _| rsx! { text { "{item}" } })
}

#[component]
fn CursorLeaf(pos: (usize, usize)) -> Element {
    use_cursor(Some(pos));
    rsx! {}
}

fn scene() -> Element {
    let shared = consume_context::<Shared>();
    shared.stdout.set(Some(use_stdout()));
    let mut rev = use_signal(|| 0usize);
    use_input(true, move |key| {
        if key.code == KeyCode::Char('u') {
            rev += 1;
        }
    });
    let _ = rev();
    let current = shared.state.borrow().clone();
    let version = current.version;
    rsx! {
        column {
            if let Some(pos) = current.cursor {
                CursorLeaf { pos }
            }
            if !current.items.is_empty() {
                StaticList { items: current.items }
            }
            for (index, line) in current.lines.iter().enumerate() {
                text { key: "{index}", id: "l{index}-{version}", "{line}" }
            }
        }
    }
}

enum Step {
    Clear,
    RerenderSame,
    Update(State, bool),
    WriteStdout(&'static str),
}

struct Scenario {
    options: Options,
    initial: State,
    steps: Vec<Step>,
}

fn mark() -> io::Result<()> {
    io::stdout().write_all(&[0])?;
    io::stdout().flush()
}

fn run_scenario(scenario: Scenario) -> io::Result<()> {
    let shared = Shared {
        state: Rc::new(RefCell::new(scenario.initial)),
        stdout: Rc::new(Cell::new(None)),
    };
    let dom = VirtualDom::new(scene);
    dom.provide_root_context(shared.clone());
    let config = FrameOptions::from(scenario.options).with_clock(|| Duration::ZERO);
    let mut renderer = Renderer::mount(dom, io::stdout(), config)?;
    mark()?;
    for step in scenario.steps {
        match step {
            Step::Clear => renderer.clear()?,
            Step::RerenderSame => renderer.render()?,
            Step::Update(next, flush) => {
                *shared.state.borrow_mut() = next;
                renderer.input(Input::Key(Key::press(KeyCode::Char('u'))))?;
                if flush {
                    renderer.wait_until_render_flush()?;
                }
            }
            Step::WriteStdout(data) => {
                shared.stdout.get().unwrap().write(data);
                renderer.input(Input::Key(Key::press(KeyCode::Char('w'))))?;
            }
        }
        mark()?;
    }
    renderer.unmount()?;
    io::stdout().flush()
}

fn base(rows: usize) -> Options {
    Options {
        columns: 20,
        rows,
        interactive: true,
        stdout_is_tty: true,
        screen_reader: false,
        max_fps: 1000,
        ..Options::default()
    }
}

fn state(
    items: &[&'static str],
    lines: &[&'static str],
    cursor: Option<(usize, usize)>,
    version: usize,
) -> State {
    State {
        items: items.to_vec(),
        lines: lines.to_vec(),
        cursor,
        version,
    }
}

pub(super) fn run() -> io::Result<()> {
    let pipe = Options {
        interactive: false,
        stdout_is_tty: false,
        ..base(5)
    };
    let scenarios = vec![
        Scenario {
            options: pipe,
            initial: state(&["st0"], &["a0", "a1"], None, 0),
            steps: vec![Step::Clear, Step::Clear],
        },
        Scenario {
            options: pipe,
            initial: state(&["st0"], &["a0", "a1"], None, 0),
            steps: vec![
                Step::Clear,
                Step::Clear,
                Step::Update(state(&["st0"], &["b0"], None, 1), true),
            ],
        },
        Scenario {
            options: Options {
                interactive: false,
                debug: true,
                ..base(5)
            },
            initial: state(&["st0"], &["a0", "a1"], None, 0),
            steps: vec![Step::Clear, Step::Clear, Step::WriteStdout("msg\n")],
        },
        Scenario {
            options: Options {
                interactive: true,
                debug: true,
                ..base(5)
            },
            initial: state(&["st0"], &["a0", "a1"], None, 0),
            steps: vec![
                Step::Clear,
                Step::Clear,
                Step::Update(state(&["st0"], &["b0"], None, 1), true),
            ],
        },
        Scenario {
            options: base(6),
            initial: state(&["st0"], &["a0", "a1"], Some((1, 0)), 0),
            steps: vec![Step::Clear, Step::Clear],
        },
        Scenario {
            options: base(6),
            initial: state(&["st0"], &["a0", "a1"], Some((1, 0)), 0),
            steps: vec![Step::Clear, Step::Clear, Step::RerenderSame],
        },
        Scenario {
            options: base(6),
            initial: state(&["st0"], &["a0", "a1"], Some((1, 0)), 0),
            steps: vec![
                Step::Clear,
                Step::Clear,
                Step::Update(state(&["st0"], &["b0"], Some((0, 0)), 1), true),
            ],
        },
        Scenario {
            options: Options {
                incremental: true,
                ..base(6)
            },
            initial: state(&[], &["a0", "a1"], Some((1, 0)), 0),
            steps: vec![Step::Clear, Step::Clear],
        },
        Scenario {
            options: Options {
                incremental: true,
                ..base(6)
            },
            initial: state(&[], &["a0", "a1"], Some((1, 0)), 0),
            steps: vec![Step::Clear, Step::Clear, Step::RerenderSame],
        },
        Scenario {
            options: base(4),
            initial: state(&[], &["f0", "f1", "f2", "f3"], None, 0),
            steps: vec![Step::Clear, Step::Clear],
        },
        Scenario {
            options: base(4),
            initial: state(&[], &["f0", "f1", "f2", "f3"], None, 0),
            steps: vec![Step::Clear, Step::Clear, Step::RerenderSame],
        },
        Scenario {
            options: Options {
                alternate_screen: true,
                ..base(5)
            },
            initial: state(&["st0"], &["a0", "a1"], None, 0),
            steps: vec![Step::Clear, Step::Clear],
        },
        Scenario {
            options: Options {
                alternate_screen: true,
                ..base(5)
            },
            initial: state(&["st0"], &["a0", "a1"], None, 0),
            steps: vec![
                Step::Clear,
                Step::Clear,
                Step::Update(state(&["st0"], &["b0"], None, 1), true),
            ],
        },
        Scenario {
            options: Options {
                screen_reader: true,
                ..base(5)
            },
            initial: state(&["st0"], &["spoken"], None, 0),
            steps: vec![Step::Clear, Step::Clear],
        },
        Scenario {
            options: Options {
                screen_reader: true,
                ..base(5)
            },
            initial: state(&["st0"], &["spoken"], None, 0),
            steps: vec![Step::Clear, Step::Clear, Step::RerenderSame],
        },
        Scenario {
            options: Options {
                stdout_is_tty: false,
                ..base(5)
            },
            initial: state(&[], &["a0", "a1"], None, 0),
            steps: vec![Step::Clear, Step::Clear],
        },
        Scenario {
            options: Options {
                max_fps: 1,
                ..base(5)
            },
            initial: state(&[], &["steady"], None, 0),
            steps: vec![
                Step::Update(state(&[], &["steady"], None, 1), false),
                Step::Clear,
                Step::Clear,
            ],
        },
        Scenario {
            options: Options {
                max_fps: 1,
                ..base(5)
            },
            initial: state(&[], &["steady"], None, 0),
            steps: vec![
                Step::Update(state(&[], &["changed"], None, 1), false),
                Step::Clear,
                Step::Clear,
            ],
        },
    ];

    for (index, scenario) in scenarios.into_iter().enumerate() {
        if index > 0 {
            io::stdout().write_all(&[1])?;
            io::stdout().flush()?;
        }
        run_scenario(scenario)?;
    }
    Ok(())
}
