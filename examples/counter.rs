use dioxus_tui::prelude::*;

#[component]
fn Counter() -> Element {
    let app = use_app();
    let mut count = use_signal(|| 0);
    use_input(true, move |key| {
        if key.kind != KeyKind::Release {
            match key.code {
                KeyCode::Char('q') => app.exit(Ok(0)),
                KeyCode::Enter => count += 1,
                _ => {}
            }
        }
    });
    let (columns, _) = use_window_size();
    rsx! {
        permanent {
            for n in 0..count() { text { key: "{n}", "Completed {n}" } }
        }
        column { border_style: "round", padding_x: 1,
            row {
                text { bold: true, color: "green", "Count {count}" }
                spacer {}
                text { "{columns} cols" }
            }
            text { dim_color: true, "Enter to count, q to quit" }
        }
    }
}

fn main() -> std::io::Result<()> {
    run(Counter)?;
    Ok(())
}
