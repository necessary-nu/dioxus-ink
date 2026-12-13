use dioxus_tui::{prelude::*, tree::NodeId};
use std::{cell::RefCell, collections::BTreeMap, io, rc::Rc};

#[derive(Default)]
struct Events {
    owner_commits: usize,
    tracked: Option<BoxRef>,
    changes: [Vec<Option<BoxMetrics>>; 2],
}

type Log = Rc<RefCell<Events>>;

#[component]
fn Watch(target: BoxRef, slot: usize) -> Element {
    let bounds = use_box_metrics(target);
    use_context::<Log>().borrow_mut().changes[slot].push(bounds);
    rsx! {}
}

#[component]
fn Owner(target: BoxRef, revision: usize) -> Element {
    use_context::<Log>().borrow_mut().owner_commits += 1;
    let version = revision.min(2);
    rsx! {
        if revision != 4 {
            for key in [version] {
                row { key: "{key}", id: "same", box_ref: target,
                    width: if revision >= 2 { 6 } else { 5 },
                    height: if revision >= 2 { 4 } else { 3 },
                    margin_top: if revision >= 2 { 1 } else { 0 },
                    border_style: (revision == 2).then_some("single"),
                }
            }
        }
    }
}

fn panel() -> Element {
    let mut stage = use_signal(|| 0usize);
    use_input(true, move |_| stage += 1);
    let target = use_box_ref();
    let peer = use_box_ref();
    use_context::<Log>().borrow_mut().tracked = Some(target);
    let step = stage();
    rsx! {
        row { width: 16, height: 5, margin_left: if step >= 3 { 2 } else { 0 },
            margin_top: if step >= 3 { 1 } else { 0 },
            row { width: if step >= 1 { 4 } else { 2 }, text { if step >= 2 { "y" } else { "x" } } }
            Owner { target, revision: step.saturating_sub(4) }
            row { id: "same", box_ref: peer, width: if step >= 4 { 3 } else { 2 }, height: 3 }
            Watch { target, slot: 0 }
            Watch { target: peer, slot: 1 }
        }
    }
}

#[derive(Debug, PartialEq)]
struct Step {
    owner_commits: usize,
    position: Option<(usize, i32, i32)>,
    changes: [Vec<Option<BoxMetrics>>; 2],
}

fn collect(columns: usize) -> io::Result<Vec<Step>> {
    let events = Log::default();
    let dom = VirtualDom::new(panel);
    dom.provide_root_context(events.clone());
    let mut view = Renderer::mount(
        dom,
        io::sink(),
        Options {
            columns,
            max_fps: 0,
            ..Default::default()
        },
    )?;
    let mut steps = Vec::new();
    let mut seen = BTreeMap::<NodeId, usize>::new();
    for stage in 0..=9 {
        if stage > 0 {
            view.input(Input::Key(Key::press(KeyCode::Enter)))?;
        }
        view.render()?;
        let mut events = events.borrow_mut();
        let target = events.tracked.unwrap();
        let position = target.node_id().map(|id| {
            let next = seen.len();
            let index = *seen.entry(id).or_insert(next);
            let m = measure_element(target);
            (index, m.x, m.y)
        });
        steps.push(Step {
            owner_commits: events.owner_commits,
            position,
            changes: std::mem::take(&mut events.changes),
        });
    }
    view.unmount()?;
    Ok(steps)
}

pub(super) fn run() -> io::Result<()> {
    for step in collect(20)? {
        let position = step
            .position
            .map_or_else(|| "-".into(), |(i, x, y)| format!("{i},{x},{y}"));
        let [a, b] = step.changes.map(|events| {
            events
                .into_iter()
                .map(|m| match m {
                    None => "-".into(),
                    Some(b) => format!(
                        "{},{},{},{},{},{}",
                        b.left, b.top, b.width, b.height, b.client_width, b.client_height
                    ),
                })
                .collect::<Vec<_>>()
                .join(";")
        });
        println!("{}|{position}|{a}|{b}", step.owner_commits);
    }
    Ok(())
}

// [spec:dtui:req:ink.hooks.metrics/test]
#[test]
fn subscriptions_follow_local_layout_across_replacements() -> Result<(), String> {
    struct Trace {
        samples: io::Result<Vec<Step>>,
        other_widths: [io::Result<Vec<Step>>; 2],
    }

    fn trace(columns: usize, others: [usize; 2]) -> Trace {
        Trace {
            samples: collect(columns),
            other_widths: others.map(collect),
        }
    }

    fn verify(
        Trace {
            samples,
            other_widths,
        }: Trace,
    ) -> Result<(), String> {
        let steps = samples.map_err(|error| error.to_string())?;
        for trace in other_widths {
            let comparison = trace.map_err(|error| error.to_string())?;
            if comparison != steps {
                return Err(format!(
                    "fixed-width bounds changed across terminals {comparison:?}"
                ));
            }
        }
        let counts = [
            [2, 2],
            [1, 1],
            [0, 0],
            [0, 0],
            [0, 1],
            [0, 0],
            [1, 1],
            [1, 0],
            [1, 1],
            [1, 1],
        ];
        if steps.len() != counts.len() {
            return Err(format!("missing layout commits {steps:?}"));
        }
        for (stage, (step, expected)) in steps.iter().zip(counts).enumerate() {
            if step.owner_commits != 1 + stage.saturating_sub(4)
                || step.changes.each_ref().map(Vec::len) != expected
            {
                return Err(format!("stage {stage} got {step:?}"));
            }
        }
        if steps[1].position != Some((0, 4, 0))
            || steps[3].position != Some((0, 6, 1))
            || steps[5].position != Some((1, 6, 1))
            || steps[6].position != Some((2, 6, 2))
            || steps[8].position.is_some()
            || steps[9].position != Some((3, 6, 2))
        {
            return Err(format!("unexpected target identity or position {steps:?}"));
        }
        let bordered = BoxMetrics {
            top: 1,
            left: 4,
            width: 6,
            height: 4,
            client_width: 4,
            client_height: 2,
        };
        let open = BoxMetrics {
            client_width: 6,
            client_height: 4,
            ..bordered
        };
        if steps[6].changes[0] != [Some(bordered)]
            || steps[7].changes[0] != [Some(open)]
            || steps[8].changes[0] != [None]
            || steps[9].changes[0] != [Some(open)]
        {
            return Err(format!("unexpected client sizes or availability {steps:?}"));
        }
        Ok(())
    }

    verify(trace(20, [18, 32]))
}
