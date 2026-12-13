use dioxus_ink::prelude::*;
use std::{
    cell::RefCell,
    io::{self, Write},
    rc::Rc,
    time::Duration,
};

const STAGES: &[(Option<&str>, usize, &str)] = &[
    (Some("A"), 1, "first"),
    (Some("A"), 1, "first"),
    (Some("A"), 2, "first"),
    (Some("AB"), 2, "first"),
    (Some("AB"), 2, "first"),
    (Some("ABCD"), 3, "first"),
    (Some("AXCD"), 3, "first"),
    (Some("A"), 3, "first"),
    (Some("AX"), 4, "first"),
    (Some(""), 5, "first"),
    (Some("Z"), 6, "first"),
    (Some("Z"), 6, "second"),
    (Some("ZY"), 6, "second"),
    (None, 7, "second"),
    (None, 7, "second"),
    (Some("Q"), 8, "first"),
];

#[component]
fn List(items: &'static str) -> Element {
    use_static_items(items.as_bytes(), |item, _| {
        let item = char::from(*item);
        rsx! { text { key: "{item}", color: "green", "{item}" } }
    })
}

fn panel() -> Element {
    let mut step = use_signal(|| 0usize);
    let output = use_stdout();
    let errors = use_stderr();
    use_input(true, move |key| match key.code {
        KeyCode::Enter => step += 1,
        _ => {
            output.write("notice");
            errors.write("warning");
            output.write_raw("direct");
        }
    });
    let (list, count, key) = STAGES[step()];
    rsx! {
        column {
            for items in list { List { key: "{key}", items } }
            text { bold: true, "count={count}" }
            text { "end" }
        }
    }
}

struct Trace(char, Rc<RefCell<Vec<String>>>);

impl Write for Trace {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.1
            .borrow_mut()
            .push(format!("{}{}", self.0, String::from_utf8_lossy(data)));
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) fn run() -> io::Result<()> {
    let mut snapshots = Vec::new();
    for interactive in [false, true] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let callback = events.clone();
        let options = Options {
            columns: 20,
            rows: 1,
            interactive,
            debug: true,
            max_fps: 1,
            ..Options::default()
        }
        .with_on_render(move |_| callback.borrow_mut().push("C".into()))
        .with_clock(|| Duration::ZERO);
        let mut renderer = Renderer::mount_with_streams(
            VirtualDom::new(panel),
            Trace('W', events.clone()),
            io::empty(),
            Trace('E', events.clone()),
            options,
        )?;
        for step in 0..STAGES.len() {
            if step > 0 {
                renderer.input(Input::Key(Key::press(KeyCode::Enter)))?;
            }
            snapshots.push(events.take().join("\x01"));
        }
        renderer.input(Input::Key(Key::press(KeyCode::Char('w'))))?;
        snapshots.push(events.take().join("\x01"));
        renderer.unmount()?;
        snapshots.push(events.take().join("\x01"));
    }
    io::stdout().write_all(snapshots.join("\0").as_bytes())
}
