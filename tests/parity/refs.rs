use dioxus_ink::{Metrics, prelude::*, tree::NodeId};
use std::{cell::Cell, collections::BTreeMap, io, rc::Rc};

#[derive(Clone, Copy)]
struct Reading {
    handle: BoxRef,
    reactive: Option<BoxMetrics>,
}

type Readings = Rc<Cell<Option<[Reading; 2]>>>;

fn panel(readings: Readings) -> Element {
    let mut stage = use_signal(|| 0usize);
    use_input(true, move |_| stage += 1);
    let primary = use_box_ref();
    let sibling = use_box_ref();
    readings.set(Some([primary, sibling].map(|handle| Reading {
        handle,
        reactive: handle.metrics(),
    })));
    let order: &[&str] = match stage() {
        0 => &["a", "b"],
        1 => &["b", "a"],
        3 => &["b"],
        _ => &["b", "c"],
    };
    rsx! {
        row { margin_left: 1, margin_top: 1, padding_left: 2, padding_top: 1,
            for &name in order {
                row { key: "{name}", id: "duplicate", border_style: "single", height: 3,
                    width: match name { "a" => 4, "b" => 6, _ => 5 },
                    box_ref: if name == "b" { Some(sibling) } else { (stage() != 5).then_some(primary) },
                }
            }
        }
    }
}

#[derive(Debug)]
struct Snapshot {
    node: Option<NodeId>,
    absolute: Option<Metrics>,
    reactive: Option<BoxMetrics>,
}

fn capture(stages: usize) -> io::Result<Vec<[Snapshot; 2]>> {
    let readings = Readings::default();
    let mut view = Renderer::mount(
        VirtualDom::new_with_props(panel, readings.clone()),
        io::sink(),
        Options {
            columns: 20,
            ..Default::default()
        },
    )?;
    let mut frames = Vec::new();
    for stage in 0..stages {
        if stage > 0 {
            view.input(Input::Key(Key::press(KeyCode::Enter)))?;
        }
        // Render subscribers scheduled by the preceding layout commit.
        view.render()?;
        frames.push(readings.get().unwrap().map(|reading| Snapshot {
            node: reading.handle.node_id(),
            absolute: reading.handle.measure(),
            reactive: reading.reactive,
        }));
    }
    view.unmount()?;
    for reading in readings.get().unwrap() {
        assert_eq!(reading.handle.node_id(), None);
        assert_eq!(reading.handle.measure(), None);
        assert_eq!(reading.handle.metrics(), None);
    }
    Ok(frames)
}

pub fn run() -> io::Result<()> {
    let mut seen = BTreeMap::new();
    for frame in capture(7)? {
        for Snapshot {
            node,
            absolute,
            reactive,
        } in frame
        {
            let Some(id) = node else {
                assert!(absolute.is_none() && reactive.is_none());
                println!("-");
                continue;
            };
            let next = seen.len();
            let index = seen.entry(id).or_insert(next);
            let a = absolute.unwrap();
            let b = reactive.unwrap();
            println!(
                "{index} {} {} {} {} {} {} {} {} {} {} {} {}",
                a.x,
                a.y,
                a.width,
                a.height,
                a.client_width,
                a.client_height,
                b.left,
                b.top,
                b.width,
                b.height,
                b.client_width,
                b.client_height,
            );
        }
    }
    Ok(())
}

// [spec:dtui:req:ink.layout.refs/test]
#[test]
fn keyed_references_track_their_mounted_nodes() -> Result<(), String> {
    struct Trace {
        frames: Vec<[Snapshot; 2]>,
    }

    fn trace(stages: usize) -> Trace {
        Trace {
            frames: capture(stages).unwrap(),
        }
    }

    fn verify(Trace { frames }: Trace) -> Result<(), String> {
        let first = &frames[0][0];
        let sibling = &frames[0][1];
        if first.node.is_none()
            || first.node == sibling.node
            || frames.iter().any(|frame| frame[1].node != sibling.node)
            || frames[1][0].node != first.node
            || frames[2][0].node == first.node
            || frames[2][0].node == frames[4][0].node
            || frames[4][0].node != frames[6][0].node
        {
            return Err(format!("wrong mounted identities {frames:?}"));
        }
        for (stage, frame) in frames.iter().enumerate() {
            for (slot, sample) in frame.iter().enumerate() {
                if slot == 0 && matches!(stage, 3 | 5) {
                    if sample.node.is_some()
                        || sample.absolute.is_some()
                        || sample.reactive.is_some()
                    {
                        return Err(format!("detached ref at stage {stage} retained {sample:?}"));
                    }
                    continue;
                }
                let (Some(_), Some(a), Some(b)) = (sample.node, sample.absolute, sample.reactive)
                else {
                    return Err(format!("missing attachment at stage {stage}, slot {slot}"));
                };
                let width = if slot == 1 {
                    6
                } else if stage < 2 {
                    4
                } else {
                    5
                };
                let left = match (stage, slot) {
                    (0, 1) => 6,
                    (1.., 0) => 8,
                    _ => 2,
                };
                if (a.x, a.y, a.width, a.client_width) != (left + 1, 2, width, width - 2)
                    || (b.left, b.top, b.width, b.client_width) != (left, 1, width, width - 2)
                {
                    return Err(format!("stage {stage}, slot {slot} got {sample:?}"));
                }
            }
        }
        Ok(())
    }

    verify(trace(7))
}
