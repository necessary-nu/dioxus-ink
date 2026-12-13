use dioxus_tui::prelude::*;
use std::{
    cell::RefCell,
    collections::VecDeque,
    io::{self, Read, Write},
    rc::Rc,
};

#[derive(Clone, Default)]
struct Pipe(Rc<RefCell<VecDeque<u8>>>);

impl Read for Pipe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut bytes = self.0.borrow_mut();
        if bytes.is_empty() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let count = bytes.len().min(buf.len());
        for slot in &mut buf[..count] {
            *slot = bytes.pop_front().unwrap();
        }
        Ok(count)
    }
}

#[derive(Clone, Default)]
struct Log(Rc<RefCell<Vec<String>>>);

impl Log {
    fn push(&self, entry: impl Into<String>) {
        self.0.borrow_mut().push(entry.into());
    }

    fn take(&self) -> Vec<String> {
        self.0.take()
    }
}

struct Harness<S: 'static> {
    pipe: Pipe,
    log: Log,
    raw: Rc<RefCell<Vec<&'static str>>>,
    state: Signal<S>,
    renderer: Renderer<io::Sink>,
    trace: Vec<String>,
}

impl<S: Clone + 'static> Harness<S> {
    fn start(app: fn() -> Element, initial: S) -> io::Result<Self> {
        let pipe = Pipe::default();
        let log = Log::default();
        let raw = Rc::new(RefCell::new(Vec::new()));
        let transitions = raw.clone();
        let stream = InputStream::with_raw_mode(pipe.clone(), move |enabled| {
            transitions
                .borrow_mut()
                .push(if enabled { "on" } else { "off" });
            Ok(())
        });
        let dom = VirtualDom::new(app);
        dom.provide_root_context(log.clone());
        let state = dom.in_scope(ScopeId::ROOT, || {
            Signal::new_in_scope(initial, ScopeId::ROOT)
        });
        dom.provide_root_context(state);
        let renderer =
            Renderer::mount_with_streams(dom, io::sink(), stream, io::sink(), Options::default())?;
        Ok(Self {
            pipe,
            log,
            raw,
            state,
            renderer,
            trace: Vec::new(),
        })
    }

    fn raw_summary(&self) -> String {
        self.raw.borrow().join(",")
    }

    fn update(&mut self, edit: impl FnOnce(&mut S)) -> io::Result<()> {
        let mut next = self.state.peek().clone();
        edit(&mut next);
        self.state.set(next);
        self.renderer.render()
    }

    fn send(&mut self, label: &str, ch: &str) -> io::Result<()> {
        let _ = self.log.take();
        self.pipe.0.borrow_mut().extend(ch.as_bytes());
        self.renderer.read_input()?;
        self.renderer.render()?;
        self.trace.push(format!(
            "{label}:{}[{}]",
            self.log.take().join(","),
            self.raw_summary()
        ));
        Ok(())
    }

    fn mark(&mut self, label: &str) {
        self.trace
            .push(format!("{label}:-[{}]", self.raw_summary()));
    }

    fn finish(mut self) -> io::Result<String> {
        self.renderer.unmount()?;
        self.trace
            .push(format!("end:[{}]", self.raw.borrow().join(",")));
        Ok(self.trace.join("|"))
    }
}

#[derive(Clone, PartialEq)]
struct NestedConfig {
    r1: bool,
    r1_default: bool,
    r2: bool,
    r_ver: u8,
    a: bool,
    la: bool,
    a_ver: u8,
    b: bool,
    lb: bool,
    show_late: bool,
    show_swap: bool,
    swap_key: &'static str,
    extra_focus: bool,
}

impl Default for NestedConfig {
    fn default() -> Self {
        Self {
            r1: true,
            r1_default: true,
            r2: true,
            r_ver: 1,
            a: true,
            la: true,
            a_ver: 1,
            b: false,
            lb: false,
            show_late: false,
            show_swap: false,
            swap_key: "s1",
            extra_focus: false,
        }
    }
}

#[component]
fn Leaf(name: &'static str, active: bool, version: u8) -> Element {
    let log = use_context::<Log>();
    use_input_with_text(active, move |input, _| {
        log.push(format!("{name}@{version}:{input}"));
    });
    rsx! {}
}

#[component]
fn Branch(
    name: &'static str,
    active: bool,
    version: u8,
    child_name: &'static str,
    child_active: bool,
) -> Element {
    let log = use_context::<Log>();
    use_input_with_text(active, move |input, _| {
        log.push(format!("{name}@{version}:{input}"));
    });
    rsx! {
        Leaf {
            name: child_name,
            active: child_active,
            version,
        }
    }
}

fn nested_app() -> Element {
    let config = use_context::<Signal<NestedConfig>>();
    let log = use_context::<Log>();
    let state = config();
    let r1_log = log.clone();
    let r2_log = log.clone();
    let r1_opts = if state.r1_default {
        InputOptions::default()
    } else {
        InputOptions::default().active(state.r1)
    };
    use_input_with_text(r1_opts, move |input, _| {
        r1_log.push(format!("R1@{}:{input}", state.r_ver));
    });
    use_input_with_text(state.r2, move |input, _| {
        r2_log.push(format!("R2:{input}"));
    });
    let _ = use_focus(FocusOptions::default().id("f").active(state.extra_focus));
    rsx! {
        Branch {
            name: "A",
            active: state.a,
            version: state.a_ver,
            child_name: "LA",
            child_active: state.la,
        }
        Branch {
            name: "B",
            active: state.b,
            version: 1,
            child_name: "LB",
            child_active: state.lb,
        }
        if state.show_late {
            Leaf { name: "LATE", active: true, version: 1 }
        }
        if state.show_swap {
            Leaf {
                key: "{state.swap_key}",
                name: state.swap_key,
                active: true,
                version: 1,
            }
        }
    }
}

fn run_nested() -> io::Result<String> {
    let mut session = Harness::start(nested_app, NestedConfig::default())?;
    session.send("init", "1")?;

    session.update(|c| {
        c.r_ver = 2;
        c.a_ver = 2;
    })?;
    session.send("replace", "2")?;

    session.update(|c| {
        c.b = true;
        c.lb = true;
    })?;
    session.send("sub-on", "3")?;

    session.update(|c| c.la = false)?;
    session.send("la-off", "4")?;

    session.update(|c| c.la = true)?;
    session.send("la-on", "5")?;

    session.update(|c| c.show_late = true)?;
    session.send("late", "6")?;

    session.update(|c| {
        c.r1_default = false;
        c.r1 = false;
        c.r2 = false;
        c.a = false;
        c.la = false;
        c.b = false;
        c.lb = false;
        c.show_late = false;
    })?;
    session.mark("all-off");

    session.update(|c| {
        c.r1 = true;
        c.a = true;
        c.la = true;
    })?;
    session.send("re-nest", "7")?;

    session.update(|c| {
        c.r1 = false;
        c.a = false;
        c.la = false;
        c.show_swap = true;
        c.swap_key = "s1";
    })?;
    session.send("swap1", "8")?;

    session.update(|c| c.swap_key = "s2")?;
    session.send("swap2", "9")?;

    session.update(|c| c.show_swap = false)?;
    session.mark("rm-last");

    session.update(|c| {
        c.extra_focus = true;
        c.r1 = true;
    })?;
    session.send("shared-on", "a")?;

    session.update(|c| c.r1 = false)?;
    session.send("focus-holds", "b")?;

    session.update(|c| c.extra_focus = false)?;
    session.mark("focus-off");

    session.update(|c| c.r1 = true)?;
    session.mark("pre-unmount");

    session.finish()
}

#[derive(Clone, PartialEq)]
struct KeyedState {
    order: Vec<&'static str>,
    k1_active: bool,
    k2_active: bool,
}

#[component]
fn KeyedItem(name: &'static str, active: bool) -> Element {
    let log = use_context::<Log>();
    let mut state = use_context::<Signal<KeyedState>>();
    use_input_with_text(active, move |input, _| {
        log.push(format!("{name}:{input}"));
        if input == "!" && name == "k1" {
            state.write().k2_active = false;
        }
    });
    rsx! {}
}

fn keyed_app() -> Element {
    let state = use_context::<Signal<KeyedState>>();
    let snapshot = state();
    rsx! {
        for &name in &snapshot.order {
            KeyedItem {
                key: "{name}",
                name,
                active: if name == "k1" { snapshot.k1_active } else { snapshot.k2_active },
            }
        }
    }
}

fn run_keyed_and_snapshot() -> io::Result<String> {
    let mut session = Harness::start(
        keyed_app,
        KeyedState {
            order: vec!["k1", "k2"],
            k1_active: false,
            k2_active: false,
        },
    )?;
    let initial = session.raw_summary();
    session.trace.push(format!("mount:[{initial}]"));

    session.update(|s| {
        s.k1_active = true;
        s.k2_active = true;
    })?;
    session.send("both", "x")?;

    session.update(|s| s.order = vec!["k2", "k1"])?;
    session.send("reorder", "y")?;

    session.send("bang", "!")?;
    session.send("after", "?")?;
    session.finish()
}

fn replay() -> io::Result<String> {
    Ok(format!(
        "{}\n{}\n",
        run_nested()?,
        run_keyed_and_snapshot()?
    ))
}

pub(super) fn run() -> io::Result<()> {
    io::stdout().write_all(replay()?.as_bytes())
}

// [spec:dtui:req:ink.input.listeners/test]
#[test]
fn input_listeners_match_ink_order_and_raw_mode() -> Result<(), String> {
    #[derive(Clone, Copy)]
    enum Suite {
        Nested,
        Keyed,
    }

    struct Trace {
        suite: Suite,
        output: String,
    }

    fn capture(suite: Suite) -> Trace {
        let output = match suite {
            Suite::Nested => run_nested().unwrap(),
            Suite::Keyed => run_keyed_and_snapshot().unwrap(),
        };
        Trace { suite, output }
    }

    fn verify(Trace { suite, output }: Trace) -> Result<(), String> {
        let (label, expected) = match suite {
            Suite::Nested => (
                "nested",
                concat!(
                    "init:LA@1:1,A@1:1,R1@1:1,R2:1[on]|",
                    "replace:LA@2:2,A@2:2,R1@2:2,R2:2[on]|",
                    "sub-on:LA@2:3,A@2:3,R1@2:3,R2:3,LB@1:3,B@1:3[on]|",
                    "la-off:A@2:4,R1@2:4,R2:4,LB@1:4,B@1:4[on]|",
                    "la-on:A@2:5,R1@2:5,R2:5,LB@1:5,B@1:5,LA@2:5[on]|",
                    "late:A@2:6,R1@2:6,R2:6,LB@1:6,B@1:6,LA@2:6,LATE@1:6[on]|",
                    "all-off:-[on,off]|",
                    "re-nest:LA@2:7,A@2:7,R1@2:7[on,off,on]|",
                    "swap1:s1@1:8[on,off,on]|",
                    "swap2:s2@1:9[on,off,on]|",
                    "rm-last:-[on,off,on,off]|",
                    "shared-on:R1@2:a[on,off,on,off,on]|",
                    "focus-holds:[on,off,on,off,on]|",
                    "focus-off:-[on,off,on,off,on,off]|",
                    "pre-unmount:-[on,off,on,off,on,off,on]|",
                    "end:[on,off,on,off,on,off,on,off]",
                ),
            ),
            Suite::Keyed => (
                "keyed",
                concat!(
                    "mount:[]|",
                    "both:k1:x,k2:x[on]|",
                    "reorder:k1:y,k2:y[on]|",
                    "bang:k1:!,k2:![on]|",
                    "after:k1:?[on]|",
                    "end:[on,off]",
                ),
            ),
        };
        if output != expected {
            return Err(format!(
                "{label} mismatch:\n  got:  {output}\n  want: {expected}"
            ));
        }
        Ok(())
    }

    let nested = capture(Suite::Nested);
    let keyed = capture(Suite::Keyed);
    verify(nested)?;
    verify(keyed)
}
