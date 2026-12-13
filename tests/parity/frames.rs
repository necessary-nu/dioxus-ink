use dioxus_ink::prelude::*;
use std::{
    cell::{Cell, RefCell},
    io::{self, Write},
    rc::Rc,
    time::Duration,
};

fn panel(timer: bool) -> Element {
    let mut count = use_signal(|| 0u32);
    use_input(true, move |_| count += 1);
    let frame = use_animation(Duration::from_millis(1), timer).frame;
    rsx! { row { text { "v{count}/{frame}" } spacer {} text { "!" } } }
}

#[derive(Default)]
struct Trace {
    now: Cell<u64>,
    events: RefCell<String>,
}

impl Trace {
    fn record(&self, event: char) {
        self.events
            .borrow_mut()
            .push_str(&format!("{}{event} ", self.now.get()));
    }
}

struct Writer {
    trace: Rc<Trace>,
    bytes: Vec<u8>,
    delayed: bool,
    waiting: bool,
}

impl Write for Writer {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.bytes.extend_from_slice(data);
        if data.contains(&b'!') {
            self.trace.record('W');
            if self.delayed {
                self.waiting = true;
            } else {
                self.trace.record('A');
            }
        }
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        if std::mem::take(&mut self.waiting) {
            self.trace.record('A');
        }
        Ok(())
    }
}

pub fn run() -> io::Result<()> {
    for delayed in [false, true] {
        for line in include_str!("frames.txt").lines() {
            let (kind, steps) = line.split_once(' ').unwrap();
            let trace = Rc::new(Trace::default());
            let mut writer = Writer {
                trace: trace.clone(),
                bytes: vec![],
                delayed,
                waiting: false,
            };
            let mut options = Options {
                interactive: true,
                columns: 20,
                ..Default::default()
            };
            if delayed {
                options.max_fps = 20;
            }
            let callback = trace.clone();
            let clock = trace.clone();
            let config = options
                .with_on_render(move |elapsed| {
                    assert!(elapsed.as_secs_f64().is_finite());
                    callback.record('C');
                })
                .with_clock(move || Duration::from_millis(clock.now.get()));
            let dom = VirtualDom::new_with_props(panel, kind == "timer");
            let mut r = Renderer::mount(dom, &mut writer, config)?;
            let mut width = options.columns;
            for step in steps.split_whitespace() {
                let ms = step.trim_end_matches(['k', '+']).parse().unwrap();
                trace.now.set(ms);
                if step.ends_with('k') {
                    r.input(Input::Key(Key::press(KeyCode::Char('x'))))?;
                } else if step.ends_with('+') {
                    width += 1;
                    r.resize(width, options.rows)?;
                } else {
                    r.tick(Duration::from_millis(ms))?;
                }
            }
            r.unmount()?;
            print!(
                "{}\0{}\0",
                trace.events.borrow(),
                String::from_utf8_lossy(&writer.bytes)
            );
        }
    }
    Ok(())
}
