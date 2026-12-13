use dioxus_tui::prelude::*;
use std::{
    cell::RefCell,
    io::{self, Write},
    rc::Rc,
};

const STYLES: [&str; 8] = [
    "defaults",
    "absolute",
    "relative",
    "static",
    "wrap",
    "narrow",
    "inherited",
    "explicit",
];

fn scene(name: &'static str) -> Element {
    let offset = matches!(name, "absolute" | "relative" | "static");
    let colored = matches!(name, "inherited" | "explicit");
    let items = if matches!(name, "wrap" | "narrow") {
        ["abcdefghij", "uvwxyz"]
    } else {
        ["AB", "C"]
    };
    let width = match name {
        "wrap" => Some(4),
        _ if offset || colored => Some(6),
        _ => None,
    };
    let direction = match name {
        "absolute" => Some("row-reverse"),
        "relative" => Some("column-reverse"),
        _ => None,
    };
    rsx! {
        row { width: 10, background_color: colored.then_some("red"),
            column { width: if name=="narrow" {5} else {8}, background_color: colored.then_some("blue"),
                text { "top" }
                permanent {
                    position: offset.then_some(name), left:offset.then_some(2), top:offset.then_some(1),
                    width: width, flex_direction:direction, gap: (name=="absolute").then_some(1),
                    text_wrap: (name=="wrap").then_some("truncate-end"),
                    padding_left: colored.then_some(1), background_color:(name=="explicit").then_some("green"),
                    for (i,item) in items.into_iter().enumerate() {
                        text { key:"{i}", wrap: if name=="wrap" && i==1 {"truncate-end"} else {"wrap"}, "{item}" }
                    }
                }
                text { "live" }
            }
        }
    }
}

fn display(name: &'static str, interactive: bool) -> io::Result<String> {
    let mut bytes = Vec::new();
    let renderer = Renderer::mount(
        VirtualDom::new_with_props(scene, name),
        &mut bytes,
        Options {
            columns: 20,
            interactive,
            screen_reader: false,
            ..Default::default()
        },
    )?;
    renderer.unmount()?;
    String::from_utf8(bytes).map_err(io::Error::other)
}

const STEPS: [&str; 8] = ["", "A", "A", "AB", "ABC", "ABCD", "ABCD", "ABCDE"];

#[component]
fn History(items: &'static str) -> Element {
    use_static_items(items.as_bytes(), |item, _| {
        let value = char::from(*item);
        rsx! {text {key:"{value}", "{value}"}}
    })
}

fn toggled(ancestor: bool) -> Element {
    let mut step = use_signal(|| 0usize);
    use_input(true, move |_| step += 1);
    let hidden = matches!(step(), 1 | 4);
    let items = STEPS[step()];
    rsx! {
        column {
            row { display: if hidden && ancestor {"none"} else {"flex"},
                if ancestor {
                    History {items:items}
                } else {
                    permanent {display: if hidden {"none"} else {"flex"},
                        for value in items.chars() {
                            text { key:"{value}", "{value}" }
                        }
                    }
                }
            }
            text { "live" }
        }
    }
}

#[derive(Clone, Default)]
struct Transcript(Rc<RefCell<String>>);
impl Write for Transcript {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0
            .borrow_mut()
            .push_str(std::str::from_utf8(data).map_err(io::Error::other)?);
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn visibility(ancestor: bool) -> io::Result<String> {
    let bytes = Transcript::default();
    let mut renderer = Renderer::mount(
        VirtualDom::new_with_props(toggled, ancestor),
        bytes.clone(),
        Options {
            screen_reader: false,
            ..Default::default()
        },
    )?;
    let mut writes = vec![bytes.0.borrow().clone()];
    for _ in 1..STEPS.len() {
        renderer.input(Input::Key(Key::press(KeyCode::Enter)))?;
        writes.push(bytes.0.borrow().clone());
    }
    renderer.unmount()?;
    writes.push(bytes.0.take());
    Ok(writes.join("|"))
}

pub(super) fn run() -> io::Result<()> {
    let mut samples = Vec::new();
    for style in STYLES {
        samples.push(display(style, true)?);
    }
    samples.extend([visibility(false)?, visibility(true)?]);
    io::stdout().write_all(samples.join("\0").as_bytes())
}

// [spec:dtui:req:ink.text.static-style/test]
#[test]
fn permanent_layout_tracks_offsets_and_visible_additions() -> Result<(), String> {
    struct Batches {
        layouts: [String; 6],
        writes: [String; 2],
    }

    fn capture(cases: [&'static str; 6]) -> Batches {
        Batches {
            layouts: cases.map(|name| display(name, false).unwrap()),
            writes: [false, true].map(|ancestor| visibility(ancestor).unwrap()),
        }
    }

    fn verify(Batches { layouts, writes }: Batches) -> Result<(), String> {
        let expected = [
            "AB\nC\n",
            "\n    C AB\n",
            "\n\n  C\n  AB\n",
            "\nAB\nC\n",
            "abcd\nefgh\nij\nuvw…\n",
            "abcde\nfghij\nuvwxy\nz\n",
        ];
        for (i, (output, history)) in layouts.iter().zip(expected).enumerate() {
            if output.strip_suffix("top\nlive\n") != Some(history) {
                return Err(format!(
                    "{} misplaced the live frame or batch {output:?}",
                    STYLES[i]
                ));
            }
        }
        let visible = "|||B\n|B\n|B\nD\n|B\nD\n|B\nD\nE\n|B\nD\nE\nlive\n";
        if writes != [visible; 2] {
            return Err(format!(
                "hidden or empty batches affected output {writes:?}"
            ));
        }
        Ok(())
    }

    verify(capture([
        "defaults", "absolute", "relative", "static", "wrap", "narrow",
    ]))
}
