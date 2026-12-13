use dioxus_tui::{LineTransform, prelude::*};
use dioxus_vdom::AttributeValue;
use std::{
    cell::RefCell,
    collections::BTreeSet,
    io::{self, Write},
};

thread_local! {
    static CALLS: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
}

fn record(event: String) {
    CALLS.with_borrow_mut(|calls| calls.insert(event));
}

fn transform(value: &str, _: usize) -> String {
    record(format!("transform-{value}"));
    value.to_ascii_uppercase()
}

#[component]
fn Probe(name: &'static str) -> Element {
    record(format!("mount-{name}"));
    use_input(true, move |_| record(format!("key-{name}")));
    rsx! {text { "{name}" }}
}

#[component]
fn History() -> Element {
    use_static_items(&["past"], |item, _| {
        record("history".into());
        rsx! {text { "{item}" }}
    })
}

fn labels() -> Element {
    let line = || AttributeValue::any_value(transform as LineTransform);
    rsx! {
        column {
            row { aria_hidden: true, History {} Probe {name:"hidden"} }
            row { aria_label: "named", aria_role: "button", Probe {name:"box"} }
            row { aria_label: "", Probe {name:"fallback"} }
            text { aria_label: "spoken", Probe {name:"text"} }
            text { aria_label: "", Probe {name:"empty"} }
            transform { aria_label:"read", transform_line:line(), Probe {name:"label"} }
            transform { aria_label:"", transform_line:line(), Probe {name:"silent"} }
            transform { transform_line:line(), Probe {name:"plain"} }
            text { "a" transform { transform_line:line(), "word" } "b" }
        }
    }
}

fn capture(screen_reader: bool) -> io::Result<String> {
    CALLS.with_borrow_mut(BTreeSet::clear);
    let mut out = Vec::new();
    let mut renderer = Renderer::mount(
        VirtualDom::new(labels),
        &mut out,
        Options {
            columns: 20,
            screen_reader,
            ..Default::default()
        },
    )?;
    renderer.input(Input::Key(Key::press(KeyCode::Char('x'))))?;
    renderer.unmount()?;
    let calls = CALLS
        .with_borrow_mut(std::mem::take)
        .into_iter()
        .collect::<Vec<_>>()
        .join(",");
    Ok(format!("{calls}|{}", String::from_utf8_lossy(&out)))
}

pub(super) fn run() -> io::Result<()> {
    io::stdout().write_all([capture(false)?, capture(true)?].join("\0").as_bytes())
}

// [spec:dtui:req:ink.access.labels/test]
#[test]
fn labels_select_rendered_children_and_callbacks() -> Result<(), String> {
    struct ResultSet {
        reader: bool,
        events: BTreeSet<String>,
        output: String,
    }

    fn observe(reader: bool) -> ResultSet {
        let captured = capture(reader).unwrap();
        let (events, output) = captured.split_once('|').unwrap();
        ResultSet {
            reader,
            events: events.split(',').map(str::to_owned).collect(),
            output: output.to_owned(),
        }
    }

    fn verify(
        ResultSet {
            reader,
            events,
            output,
        }: ResultSet,
    ) -> Result<(), String> {
        let mut children = vec!["fallback", "empty", "plain"];
        let mut expected = BTreeSet::new();
        let content = if reader {
            "button: named\nfallback\nspoken\nempty\nread\nplain\nawordb\n"
        } else {
            children.extend(["hidden", "box", "text", "label", "silent"]);
            expected.insert("history".to_owned());
            for value in ["label", "silent", "plain", "word"] {
                expected.insert(format!("transform-{value}"));
            }
            "past\nhidden\nbox\nfallback\ntext\nempty\nLABEL\nSILENT\nPLAIN\naWORDb\n"
        };
        for name in children {
            expected.insert(format!("mount-{name}"));
            expected.insert(format!("key-{name}"));
        }
        if events != expected || output != content {
            return Err(format!(
                "reader {reader} ran {events:?} and produced {output:?}"
            ));
        }
        Ok(())
    }

    for reader in [false, true] {
        verify(observe(reader))?;
    }
    Ok(())
}

#[test]
fn changing_labels_drops_and_remounts_handlers() {
    fn toggle() -> Element {
        let mut step = use_signal(|| 0u8);
        use_input(true, move |_| step += 1);
        let label = if step() == 2 { "named" } else { "" };
        rsx! {
            column {
                row { aria_hidden: step()==1, aria_label: label,
                    Probe {name:"toggled"}
                    text { bold: step() > 0, "{step}" }
                }
                text { "tail{step}" }
            }
        }
    }
    CALLS.with_borrow_mut(BTreeSet::clear);
    let mut session = Renderer::mount(
        VirtualDom::new(toggle),
        io::sink(),
        Options {
            screen_reader: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(session.frame.plain(), "toggled0\ntail0");
    for (frame, key, mount) in [
        ("tail1", true, false),
        ("named\ntail2", false, false),
        ("toggled3\ntail3", false, true),
        ("toggled4\ntail4", true, false),
    ] {
        CALLS.with_borrow_mut(BTreeSet::clear);
        session
            .input(Input::Key(Key::press(KeyCode::Enter)))
            .unwrap();
        assert_eq!(session.frame.plain(), frame);
        let seen = CALLS.with_borrow_mut(std::mem::take);
        assert_eq!(seen.contains("key-toggled"), key);
        assert_eq!(seen.contains("mount-toggled"), mount);
    }
    session.unmount().unwrap();
}
