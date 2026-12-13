use dioxus_ink::{Metrics, prelude::*};
use std::{
    cell::Cell,
    io::{self, Write},
    rc::Rc,
};

type Reading = (BoxRef, Option<BoxMetrics>);

#[derive(Default, Clone)]
struct Probe {
    reading: Rc<Cell<Option<Reading>>>,
    rows: Rc<Cell<usize>>,
}

impl Write for Probe {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let added = data.iter().filter(|&&byte| byte == b'\n').count();
        self.rows.set(self.rows.get() + added);
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn panel(probe: Probe) -> Element {
    let mut stage = use_signal(|| 0usize);
    use_input(true, move |_| stage += 1);
    let target = use_box_ref();
    let local = target.metrics();
    if probe.reading.get().is_none() {
        assert_eq!(measure_element(None), Metrics::default());
        assert_eq!(local, None);
        assert_eq!(target.measure(), None);
        assert_eq!(measure_element(target), Metrics::default());
    }
    probe.reading.set(Some((target, local)));
    let step = stage();
    let items = if step >= 4 { 2 } else { 1 };
    rsx! {
        column {
            permanent {
                for item in 0..items {
                    text { key: "{item}", "history-{item}" }
                }
            }
            if matches!(step, 0 | 7) {
                row { box_ref: target, width: 0, height: 0 }
            } else if !matches!(step, 1 | 6) {
                row {
                    margin_left: if step >= 5 { 3 } else { 1 }, margin_top: if step >= 5 { 2 } else { 1 },
                    width: 13, height: 6, overflow: "hidden",
                    content_offset_x: if step >= 3 { 2 } else { 0 }, content_offset_y: if step >= 3 { 1 } else { 0 },
                    row { margin_left: 1, width: 16, height: 8, flex_shrink: 0, padding_left: 1, padding_top: 1,
                        row { box_ref: target, margin_left: 2, margin_top: 1, width: 8, height: 4,
                            border_style: "single", padding_left: 1, text { "x" }
                        }
                    }
                }
            }
        }
    }
}

#[derive(Debug)]
struct Snapshot {
    rows: usize,
    attached: bool,
    absolute: Metrics,
    local: Option<BoxMetrics>,
}

fn snapshots(columns: usize) -> io::Result<Vec<Snapshot>> {
    let probe = Probe::default();
    let dom = VirtualDom::new_with_props(panel, probe.clone());
    let mut view = Renderer::mount(
        dom,
        probe.clone(),
        Options {
            columns,
            rows: 24,
            max_fps: 0,
            ..Default::default()
        },
    )?;
    let mut steps = Vec::new();
    for stage in 0..=8 {
        if stage > 0 {
            view.input(Input::Key(Key::press(KeyCode::Enter)))?;
        }
        view.render()?;
        let (target, local) = probe.reading.get().unwrap();
        let absolute = measure_element(target);
        assert_eq!(absolute, measure_element(target.node_id().map(|_| target)));
        if matches!(stage, 2..=5 | 8) {
            let (dx, dy) = if stage >= 3 { (2, 1) } else { (0, 0) };
            let x = (absolute.x + 2 - dx) as usize;
            let y = (absolute.y + 1 - dy) as usize;
            assert_eq!(view.frame.rows[y][x].symbol, "x", "scroll at stage {stage}");
        }
        steps.push(Snapshot {
            rows: probe.rows.get(),
            attached: target.measure().is_some(),
            absolute,
            local,
        });
    }
    view.unmount()?;
    Ok(steps)
}

pub(super) fn run() -> io::Result<()> {
    for s in snapshots(20)? {
        let m = s.absolute;
        let b = s.local.unwrap_or_default();
        println!(
            "{} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
            s.rows,
            u8::from(s.attached),
            u8::from(s.local.is_some()),
            m.x,
            m.y,
            m.width,
            m.height,
            m.client_width,
            m.client_height,
            b.left,
            b.top,
            b.width,
            b.height,
            b.client_width,
            b.client_height
        );
    }
    Ok(())
}

// [spec:dtui:req:ink.hooks.geometry/test]
#[test]
fn scrolling_and_static_rows_preserve_geometry() -> Result<(), String> {
    struct Trace {
        samples: io::Result<Vec<Snapshot>>,
    }
    fn capture(columns: usize) -> Trace {
        Trace {
            samples: snapshots(columns),
        }
    }
    fn verify(Trace { samples }: Trace) -> Result<(), String> {
        let steps = samples.map_err(|error| error.to_string())?;
        if steps.len() != 9 {
            return Err(format!("expected nine samples, got {steps:?}"));
        }
        for (stage, sample) in steps.into_iter().enumerate() {
            let attached = !matches!(stage, 1 | 6);
            let mut absolute = Metrics::default();
            let mut local = BoxMetrics::default();
            if matches!(stage, 2..=5 | 8) {
                let (x, y) = if stage >= 5 { (7, 4) } else { (5, 3) };
                absolute = Metrics {
                    x,
                    y,
                    width: 8,
                    height: 4,
                    client_width: 6,
                    client_height: 2,
                };
                local = BoxMetrics {
                    left: 3,
                    top: 2,
                    width: 8,
                    height: 4,
                    client_width: 6,
                    client_height: 2,
                };
            }
            if sample.rows != 1 + usize::from(stage >= 4)
                || sample.attached != attached
                || sample.absolute != absolute
                || sample.local != attached.then_some(local)
            {
                return Err(format!("stage {stage} got {sample:?}"));
            }
        }
        Ok(())
    }
    verify(capture(16))?;
    verify(capture(20))?;
    verify(capture(40))
}
