use super::input_keys::ChunkQueue;
use dioxus_ink::prelude::*;
use std::{
    cell::{Cell, RefCell},
    io::{self, Write},
    rc::Rc,
    task::{Poll, Waker},
};

#[derive(Clone, Default)]
struct Latch {
    ready: Rc<Cell<bool>>,
    waker: Rc<RefCell<Option<Waker>>>,
}

impl Latch {
    fn open(&self) {
        self.ready.set(true);
        if let Some(waker) = self.waker.borrow_mut().take() {
            waker.wake();
        }
    }

    async fn wait(&self) {
        std::future::poll_fn(|cx| {
            if self.ready.get() {
                Poll::Ready(())
            } else {
                *self.waker.borrow_mut() = Some(cx.waker().clone());
                Poll::Pending
            }
        })
        .await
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

struct TraceWriter(Log);

impl Write for TraceWriter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0.push(format!(
            "echo:{}",
            String::from_utf8_lossy(data).replace('\n', "|")
        ));
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Clone)]
struct Harness {
    log: Log,
    susp_gate: Latch,
    trans_gate: Latch,
    trigger: Rc<RefCell<Option<Box<dyn FnMut()>>>>,
}

fn key_label<'a>(text: &'a str, key: &Key) -> &'a str {
    match key.code {
        KeyCode::Up => "UP",
        _ => text,
    }
}

#[component]
fn SuspendedPane(active: bool) -> Element {
    let gate = consume_context::<Harness>().susp_gate;
    let mut ready = use_signal(|| false);
    if active && !ready() {
        suspend(spawn(async move {
            gate.wait().await;
            ready.set(true);
        }))?;
    }
    let status = if active { "pane:ready" } else { "pane:idle" };
    rsx! { text { "{status}" } }
}

#[component]
fn ChildListener() -> Element {
    let log = consume_context::<Harness>().log;
    use_input_with_text(true, move |text, key| {
        assert_eq!(current_update_priority(), EventPriority::Discrete);
        log.push(format!("cb:child:{}", key_label(text, &key)));
    });
    rsx! {}
}

fn scene() -> Element {
    let harness = consume_context::<Harness>();
    let mut typed = use_signal(String::new);
    let mut tab = use_signal(|| "home");
    let mut show_pane = use_signal(|| false);
    let (pending, transition) = use_transition();
    let deferred = use_deferred_value(typed(), None);

    *harness.trigger.borrow_mut() = Some(Box::new(move || {
        transition.start(move || tab.set("deferred"));
    }));

    let log = harness.log.clone();
    let trans_gate = harness.trans_gate.clone();
    use_input_with_text(true, move |text, key| {
        assert_eq!(current_update_priority(), EventPriority::Discrete);
        let label = key_label(text, &key);
        log.push(format!("cb:parent:{label}"));
        match label {
            "S" => show_pane.set(true),
            "T" => {
                let gate = trans_gate.clone();
                transition.start_async(async move {
                    gate.wait().await;
                    tab.set("reports");
                });
            }
            "M" => {
                typed.write().push('m');
                transition.start(move || tab.set("summary"));
            }
            _ => typed.write().push_str(label),
        }
    });

    rsx! {
        column {
            ChildListener {}
            text { "in={typed} def={deferred} pend={pending} tab={tab}" }
            SuspenseBoundary {
                fallback: |_| rsx! { text { "pane:loading" } },
                SuspendedPane { active: show_pane() }
            }
        }
    }
}

fn drive_mode(concurrent: bool) -> io::Result<Vec<String>> {
    let mode = if concurrent { "concurrent" } else { "sync" };
    let log = Log::default();
    let pipe = ChunkQueue::default();
    let harness = Harness {
        log: log.clone(),
        susp_gate: Latch::default(),
        trans_gate: Latch::default(),
        trigger: Rc::new(RefCell::new(None)),
    };
    let dom = VirtualDom::new(scene);
    dom.provide_root_context(harness.clone());
    let render_log = log.clone();
    let config = Options {
        columns: 60,
        rows: 10,
        interactive: true,
        debug: true,
        concurrent,
        ..Options::default()
    }
    .with_on_render(move |_| render_log.push("render"));
    let mut renderer = Renderer::mount_with_streams(
        dom,
        TraceWriter(log.clone()),
        InputStream::from(pipe.clone()),
        io::sink(),
        config,
    )?;
    let mut lines = Vec::new();
    let mut record = |stage: &str| {
        lines.push(format!("{mode} {stage}: {}", log.take().join(" -> ")));
    };

    renderer.flush_concurrent()?;
    record("mount");

    pipe.push("S");
    renderer.read_input()?;
    renderer.flush_concurrent()?;
    record("suspend");

    pipe.push("a");
    renderer.read_input()?;
    renderer.flush_concurrent()?;
    record("key-while-suspended");

    pipe.push("b\x1b[Ac");
    renderer.read_input()?;
    renderer.flush_concurrent()?;
    record("multi-event-chunk");

    pipe.push("T");
    renderer.read_input()?;
    renderer.flush_concurrent()?;
    record("transition-start");

    pipe.push("d");
    renderer.read_input()?;
    renderer.flush_concurrent()?;
    record("key-during-transition");

    harness.trans_gate.open();
    renderer.flush_concurrent()?;
    record("transition-resolve");

    pipe.push("M");
    renderer.read_input()?;
    renderer.flush_concurrent()?;
    record("mixed-key-and-transition");

    if let Some(trigger) = harness.trigger.borrow_mut().as_mut() {
        trigger();
    }
    renderer.render()?;
    pipe.push("z");
    renderer.read_input()?;
    renderer.flush_concurrent()?;
    record("key-during-deferred-transition");

    harness.susp_gate.open();
    renderer.flush_concurrent()?;
    record("suspense-resolve");

    renderer.unmount()?;
    Ok(lines)
}

pub(super) fn run() -> io::Result<()> {
    for concurrent in [false, true] {
        for line in drive_mode(concurrent)? {
            println!("{line}");
        }
    }
    Ok(())
}

// [spec:dtui:req:ink.input.priority/test]
#[test]
fn input_priority_orders_callbacks_echo_and_deferred_commits() -> Result<(), String> {
    const STAGES: &[(&str, &str)] = &[
        (
            "mount",
            "echo:in= def= pend=false tab=home|pane:idle -> render",
        ),
        (
            "suspend",
            "cb:child:S -> cb:parent:S -> echo:in= def= pend=false tab=home|pane:loading -> render",
        ),
        (
            "key-while-suspended",
            "cb:child:a -> cb:parent:a -> echo:in=a def= pend=false tab=home|pane:loading -> render -> echo:in=a def=a pend=false tab=home|pane:loading -> render",
        ),
        (
            "multi-event-chunk",
            "cb:child:b -> cb:parent:b -> cb:child:UP -> cb:parent:UP -> cb:child:c -> cb:parent:c -> echo:in=abUPc def=a pend=false tab=home|pane:loading -> render -> echo:in=abUPc def=abUPc pend=false tab=home|pane:loading -> render",
        ),
        (
            "transition-start",
            "cb:child:T -> cb:parent:T -> echo:in=abUPc def=abUPc pend=true tab=home|pane:loading -> render",
        ),
        (
            "key-during-transition",
            "cb:child:d -> cb:parent:d -> echo:in=abUPcd def=abUPc pend=true tab=home|pane:loading -> render -> echo:in=abUPcd def=abUPcd pend=true tab=home|pane:loading -> render",
        ),
        (
            "transition-resolve",
            "echo:in=abUPcd def=abUPcd pend=false tab=reports|pane:loading -> render",
        ),
        (
            "mixed-key-and-transition",
            "cb:child:M -> cb:parent:M -> echo:in=abUPcdm def=abUPcd pend=true tab=reports|pane:loading -> render -> echo:in=abUPcdm def=abUPcdm pend=false tab=summary|pane:loading -> render",
        ),
        (
            "key-during-deferred-transition",
            "echo:in=abUPcdm def=abUPcdm pend=true tab=summary|pane:loading -> render -> cb:child:z -> cb:parent:z -> echo:in=abUPcdmz def=abUPcdm pend=true tab=summary|pane:loading -> render -> echo:in=abUPcdmz def=abUPcdmz pend=false tab=deferred|pane:loading -> render",
        ),
        (
            "suspense-resolve",
            "echo:in=abUPcdmz def=abUPcdmz pend=false tab=deferred|pane:ready -> render",
        ),
    ];

    struct Trace {
        concurrent: bool,
        lines: Vec<String>,
    }

    fn capture(concurrent: bool) -> Trace {
        Trace {
            concurrent,
            lines: drive_mode(concurrent).unwrap(),
        }
    }

    fn verify(Trace { concurrent, lines }: Trace) -> Result<(), String> {
        let mode = if concurrent { "concurrent" } else { "sync" };
        let expected: Vec<String> = STAGES
            .iter()
            .map(|(stage, body)| format!("{mode} {stage}: {body}"))
            .collect();
        if lines != expected {
            return Err(format!(
                "{mode} mismatch:\ngot:  {lines:#?}\nwant: {expected:#?}"
            ));
        }
        Ok(())
    }

    for concurrent in [false, true] {
        verify(capture(concurrent))?;
    }
    Ok(())
}
