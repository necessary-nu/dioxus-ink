use dioxus_ink::prelude::*;
use std::{
    cell::RefCell,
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
struct Trace(Rc<RefCell<Vec<String>>>);

impl Write for Trace {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0
            .borrow_mut()
            .push(String::from_utf8_lossy(data).replace('\n', "|"));
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Clone)]
struct Gates {
    transition: Gate,
    detail: Gate,
}

#[component]
fn AsyncDetail(show: bool) -> Element {
    let gate = consume_context::<Gates>().detail;
    let mut ready = use_signal(|| false);
    if show && !ready() {
        suspend(spawn(async move {
            gate.wait().await;
            ready.set(true);
        }))?;
    }
    let status = if show { "detail:ready" } else { "detail:off" };
    rsx! { text { "{status}" } }
}

fn panel() -> Element {
    let mut typed = use_signal(String::new);
    let mut tab = use_signal(|| "home");
    let mut show_detail = use_signal(|| false);
    let (pending, transition) = use_transition();
    let deferred = use_deferred_value(typed(), None);
    let label = use_deferred_value("live", "init");
    let trans_gate = consume_context::<Gates>().transition;
    use_input(true, move |key| match key.code {
        KeyCode::Char('T') => {
            let gate = trans_gate.clone();
            transition.start_async(async move {
                gate.wait().await;
                tab.set("reports");
            });
        }
        KeyCode::Char('1') => {
            typed.write().push('1');
            transition.start(move || tab.set("summary"));
        }
        KeyCode::Char('S') => show_detail.set(true),
        KeyCode::Char(ch) => typed.write().push(ch),
        _ => {}
    });
    rsx! {
        column {
            text { "in={typed} def={deferred} lbl={label} pend={pending} tab={tab}" }
            SuspenseBoundary {
                fallback: |_| rsx! { text { "detail:loading" } },
                AsyncDetail { show: show_detail() }
            }
        }
    }
}

pub(super) fn run() -> io::Result<()> {
    for concurrent in [false, true] {
        let mode = if concurrent { "concurrent" } else { "sync" };
        let frames = Rc::new(RefCell::new(Vec::new()));
        let gates = Gates {
            transition: Gate::default(),
            detail: Gate::default(),
        };
        let dom = VirtualDom::new(panel);
        dom.provide_root_context(gates.clone());
        let options = Options {
            columns: 60,
            rows: 10,
            interactive: true,
            debug: true,
            concurrent,
            ..Options::default()
        };
        let mut renderer = Renderer::mount(dom, Trace(frames.clone()), options)?;
        let record = |stage: &str| {
            println!("{mode} {stage}: {}", frames.take().join(" -> "));
        };
        record("immediate");
        renderer.flush_concurrent()?;
        record("mount");

        renderer.input(Input::Key(Key::press(KeyCode::Char('T'))))?;
        renderer.flush_concurrent()?;
        record("transition-start");

        renderer.input(Input::Key(Key::press(KeyCode::Char('a'))))?;
        renderer.flush_concurrent()?;
        record("urgent-during-transition");

        gates.transition.resolve();
        renderer.flush_concurrent()?;
        record("transition-resolve");

        renderer.input(Input::Key(Key::press(KeyCode::Char('1'))))?;
        renderer.flush_concurrent()?;
        record("mixed-update");

        renderer.input(Input::Key(Key::press(KeyCode::Char('S'))))?;
        renderer.flush_concurrent()?;
        record("suspense-fallback");

        renderer.input(Input::Key(Key::press(KeyCode::Char('b'))))?;
        renderer.flush_concurrent()?;
        record("urgent-during-suspense");

        gates.detail.resolve();
        renderer.flush_concurrent()?;
        record("suspense-resolve");

        renderer.unmount()?;
    }
    Ok(())
}
