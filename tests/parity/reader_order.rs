use dioxus_tui::prelude::*;
use std::{
    cell::RefCell,
    io::{self, Write},
    rc::Rc,
};

#[derive(Clone, Default)]
struct Tape(Rc<RefCell<Vec<u8>>>);

impl Write for Tape {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn order_tree() -> Element {
    rsx! {
        row {
            text { "r1" }
            spacer {}
            text { "" }
            row { display: "none", text { "skip" } }
            row { aria_hidden: true, text { "aria" } }
            text { "r2" }
            text { "r3" }
        }
        row { flex_direction: "row-reverse",
            text { "first" }
            column { flex_direction: "column-reverse",
                text { "c1" }
                row { display: "none", text { "hidden" } }
                text { "c2" }
            }
            text { "last" }
        }
        column {
            text { "k1" }
            row { display: "none",
                row { display: "flex", text { "nested" } }
            }
            row { aria_hidden: true, text { "gone" } }
            text { "k2" }
        }
        column { flex_direction: "column-reverse",
            text { "bottom" }
            row {
                text { "x" }
                text { "y" }
            }
            text { "top" }
        }
        text { "tail" }
    }
}

fn static_direction_scene(direction: &'static str) -> Element {
    rsx! {
        permanent { flex_direction: direction,
            text { key: "0", "one" }
            text { key: "1", "two" }
        }
        text { "live" }
    }
}

const ITEMS: [&str; 7] = ["a", "ab", "ab", "abc", "abc", "abcd", "abcde"];

#[component]
fn History(items: &'static str) -> Element {
    use_static_items(items.as_bytes(), |item, _| {
        let value = char::from(*item);
        rsx! { text { key: "{value}", "{value}" } }
    })
}

fn toggled_scene(mode: &'static str) -> Element {
    let mut step = use_signal(|| 0usize);
    use_input(true, move |_| step += 1);
    let current = step();
    let hidden = matches!(current, 1 | 5);
    let items = ITEMS[current];
    let tail = match current {
        2..=4 => "stay".to_owned(),
        n => n.to_string(),
    };
    rsx! {
        row {
            display: if hidden && mode == "ancestor-display" { "none" } else { "flex" },
            aria_hidden: hidden && mode == "ancestor-aria",
            if mode == "self-display" {
                permanent { display: if hidden { "none" } else { "flex" },
                    for ch in items.chars() {
                        text { key: "{ch}", "{ch}" }
                    }
                }
            } else {
                History { items }
            }
        }
        row {
            text { "lead" }
            row { display: if hidden { "none" } else { "flex" }, text { "mid" } }
            text { "{tail}" }
        }
    }
}

fn interactive_options() -> Options {
    Options {
        interactive: true,
        stdout_is_tty: false,
        screen_reader: true,
        columns: 40,
        rows: 24,
        ..Options::default()
    }
}

fn capture_order() -> io::Result<String> {
    let mut out = Vec::new();
    let app = Renderer::mount(
        VirtualDom::new(order_tree),
        &mut out,
        Options {
            columns: 40,
            screen_reader: true,
            ..Options::default()
        },
    )?;
    app.unmount()?;
    String::from_utf8(out).map_err(io::Error::other)
}

fn capture_direction(direction: &'static str) -> io::Result<String> {
    let tape = Tape::default();
    let app = Renderer::mount(
        VirtualDom::new_with_props(static_direction_scene, direction),
        tape.clone(),
        interactive_options(),
    )?;
    let first = String::from_utf8(tape.0.take()).map_err(io::Error::other)?;
    app.unmount()?;
    let end = String::from_utf8(tape.0.take()).map_err(io::Error::other)?;
    Ok([first, end].join("\x1f"))
}

fn capture_toggled(mode: &'static str) -> io::Result<String> {
    let tape = Tape::default();
    let mut app = Renderer::mount(
        VirtualDom::new_with_props(toggled_scene, mode),
        tape.clone(),
        interactive_options(),
    )?;
    let mut chunks = vec![String::from_utf8(tape.0.take()).map_err(io::Error::other)?];
    for _ in 1..ITEMS.len() {
        app.input(Input::Key(Key::press(KeyCode::Enter)))?;
        chunks.push(String::from_utf8(tape.0.take()).map_err(io::Error::other)?);
    }
    app.unmount()?;
    chunks.push(String::from_utf8(tape.0.take()).map_err(io::Error::other)?);
    Ok(chunks.join("\x1f"))
}

pub(super) fn run() -> io::Result<()> {
    let mut samples = vec![capture_order()?];
    for direction in ["column", "column-reverse", "row", "row-reverse"] {
        samples.push(capture_direction(direction)?);
    }
    for mode in ["ancestor-display", "ancestor-aria", "self-display"] {
        samples.push(capture_toggled(mode)?);
    }
    io::stdout().write_all(samples.join("\0").as_bytes())
}
