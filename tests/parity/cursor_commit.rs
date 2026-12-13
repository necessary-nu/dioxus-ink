use dioxus_ink::prelude::*;
use std::{
    cell::{Cell, RefCell},
    io::{self, Write},
    rc::Rc,
    task::{Poll, Waker},
};

#[derive(Clone, Default)]
struct Gate(Rc<RefCell<GateState>>);

#[derive(Default)]
struct GateState {
    ready: bool,
    wakers: Vec<Waker>,
}

impl Gate {
    fn resolve(&self) {
        let wakers = {
            let mut state = self.0.borrow_mut();
            state.ready = true;
            std::mem::take(&mut state.wakers)
        };
        for waker in wakers {
            waker.wake();
        }
    }

    async fn wait(&self) {
        std::future::poll_fn(|cx| {
            let mut state = self.0.borrow_mut();
            if state.ready {
                Poll::Ready(())
            } else {
                state.wakers.push(cx.waker().clone());
                Poll::Pending
            }
        })
        .await
    }
}

#[derive(Clone)]
struct Harness {
    abandoned: Gate,
    resolvable: Gate,
    abandoned_runs: Rc<Cell<usize>>,
    peer_runs: Rc<Cell<usize>>,
}

#[component]
fn CursorLeaf(pos: Option<(usize, usize)>) -> Element {
    use_cursor(pos);
    rsx! {}
}

#[component]
fn SuspendedLeaf(pos: Option<(usize, usize)>, resolvable: bool) -> Element {
    let harness = consume_context::<Harness>();
    let gate = if resolvable {
        harness.resolvable.clone()
    } else {
        harness.abandoned_runs.set(harness.abandoned_runs.get() + 1);
        harness.abandoned.clone()
    };
    let mut ready = use_signal(|| false);
    use_cursor(pos);
    if !ready() {
        suspend(spawn(async move {
            gate.wait().await;
            ready.set(true);
        }))?;
    }
    rsx! {}
}

#[component]
fn PeerLeaf(pos: Option<(usize, usize)>) -> Element {
    let harness = consume_context::<Harness>();
    harness.peer_runs.set(harness.peer_runs.get() + 1);
    use_cursor(pos);
    rsx! {}
}

#[component]
fn Blocker(resolvable: bool) -> Element {
    let harness = consume_context::<Harness>();
    let gate = if resolvable {
        harness.resolvable.clone()
    } else {
        harness.abandoned.clone()
    };
    let mut ready = use_signal(|| false);
    if !ready() {
        suspend(spawn(async move {
            gate.wait().await;
            ready.set(true);
        }))?;
    }
    rsx! {}
}

fn scene() -> Element {
    let mut stage = use_signal(|| '0');
    use_input(true, move |key| {
        if let KeyCode::Char(ch) = key.code {
            stage.set(ch);
        }
    });
    rsx! {
        row {
            text { "constant" }
            match stage() {
                '0' => rsx! { CursorLeaf { pos: Some((2, 0)) } },
                '1' => rsx! {
                    CursorLeaf { pos: Some((2, 0)) }
                    SuspenseBoundary {
                        fallback: |_| rsx! {},
                        SuspendedLeaf { pos: Some((9, 0)), resolvable: false }
                    }
                },
                '2' => rsx! {
                    CursorLeaf { pos: Some((2, 0)) }
                    SuspenseBoundary {
                        fallback: |_| rsx! {},
                        PeerLeaf { pos: Some((8, 0)) }
                        Blocker { resolvable: false }
                    }
                },
                '3' => rsx! {
                    SuspenseBoundary {
                        fallback: |_| rsx! {},
                        SuspendedLeaf { pos: Some((9, 0)), resolvable: false }
                    }
                },
                '4' => rsx! { CursorLeaf { pos: Some((5, 0)) } },
                '5' => rsx! { CursorLeaf { pos: None } },
                '6' => rsx! {
                    SuspenseBoundary {
                        fallback: |_| rsx! {},
                        SuspendedLeaf { pos: Some((6, 0)), resolvable: true }
                    }
                },
                _ => rsx! {},
            }
        }
    }
}

pub(super) fn run() -> io::Result<()> {
    let harness = Harness {
        abandoned: Gate::default(),
        resolvable: Gate::default(),
        abandoned_runs: Rc::new(Cell::new(0)),
        peer_runs: Rc::new(Cell::new(0)),
    };
    let dom = VirtualDom::new(scene);
    dom.provide_root_context(harness.clone());
    let options = Options {
        columns: 20,
        rows: 10,
        interactive: true,
        stdout_is_tty: true,
        screen_reader: false,
        max_fps: 1000,
        concurrent: true,
        ..Options::default()
    };
    let mut renderer = Renderer::mount(dom, io::stdout(), options)?;
    renderer.flush_concurrent()?;

    for ch in ['1', '2', '3', '4', '5', '6'] {
        print!("\0");
        io::stdout().flush()?;
        renderer.input(Input::Key(Key::press(KeyCode::Char(ch))))?;
        renderer.flush_concurrent()?;
    }

    print!("\0");
    io::stdout().flush()?;
    harness.resolvable.resolve();
    renderer.flush_concurrent()?;

    print!("\0");
    io::stdout().flush()?;
    renderer.unmount()?;

    if harness.abandoned_runs.get() < 2 || harness.peer_runs.get() < 1 {
        return Err(io::Error::other(format!(
            "suspended renders did not run (abandoned={}, peer={})",
            harness.abandoned_runs.get(),
            harness.peer_runs.get()
        )));
    }
    Ok(())
}
