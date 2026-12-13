use dioxus_ink::prelude::*;
use std::io::{self, Write};

fn sample(first: usize) -> Element {
    let mut index = use_signal(move || first);
    use_input(true, move |_| index += 1);
    let initial = AriaState::default();
    let state = match index() {
        0 => Some(
            initial
                .selected(false)
                .busy(true)
                .readonly(true)
                .checked(true)
                .required(true)
                .expanded(true)
                .disabled(true)
                .multiline(true)
                .multiselectable(true)
                .selected(true),
        ),
        1 => Some(
            initial
                .busy(false)
                .expanded(true)
                .required(false)
                .checked(true),
        ),
        2 => Some(initial.disabled(true).selected(false)),
        3 => Some(initial.disabled(false).selected(false)),
        4 => Some(initial.checked(true)),
        _ => None,
    };
    rsx! {
        column {
            row { aria_role: "option", aria_state: state.clone(), text { "item" } }
            row { aria_state: state, text { "item" } }
        }
    }
}

fn output(step: usize) -> io::Result<String> {
    let mut bytes = vec![];
    let options = Options {
        screen_reader: true,
        columns: 20,
        ..Options::default()
    };
    let dom = VirtualDom::new_with_props(sample, step.saturating_sub(1));
    let mut app = Renderer::mount(dom, &mut bytes, options)?;
    if step != 0 {
        app.input(Input::Key(Key::press(KeyCode::Enter)))?;
    }
    app.unmount()?;
    String::from_utf8(bytes).map_err(io::Error::other)
}

pub(super) fn run() -> io::Result<()> {
    let outputs = (0..6).map(output).collect::<io::Result<Vec<_>>>()?;
    io::stdout().write_all(outputs.join("\0").as_bytes())
}

#[test]
fn state_order_and_punctuation_follow_live_changes() -> Result<(), String> {
    let labels = [
        "selected, busy, readonly, checked, required, expanded, disabled, multiline, multiselectable",
        "expanded, checked",
        "disabled",
        "",
        "checked",
        "",
    ];
    for (step, label) in labels.into_iter().enumerate() {
        let line = if label.is_empty() {
            "item".into()
        } else {
            format!("({label}) item")
        };
        let spoken = output(step).map_err(|error| error.to_string())?;
        if spoken != format!("option: {line}\n{line}\n") {
            return Err(format!("step {step} announced {spoken:?}"));
        }
    }
    Ok(())
}
