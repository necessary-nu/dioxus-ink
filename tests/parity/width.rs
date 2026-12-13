use dioxus_tui::prelude::*;
use std::io;

const WIDTHS: [f64; 7] = [0., 0.001, 0.25, 0.5, 0.75, 1., 0.];
const MODES: [&str; 6] = [
    "wrap",
    "hard",
    "truncate",
    "truncate-start",
    "truncate-middle",
    "truncate-end",
];

fn samples() -> Element {
    let mut stage = use_signal(|| 0usize);
    use_input(true, move |_| stage += 1);
    let step = stage();
    let width = WIDTHS[step];
    rsx! {
        column {
            text { "{width}" }
            for mode in MODES {
                column { key: "{mode}",
                    text { "{mode}" }
                    row { width, text { wrap: mode, "A界{step}\nc\n\n界z" } }
                    text { "|" }
                    column { width, text { wrap: mode, "a{step}" } }
                    text { "!" }
                }
            }
        }
    }
}

pub fn run() -> io::Result<()> {
    let options = Options {
        columns: 20,
        debug: true,
        ..Options::default()
    };
    let mut app = Renderer::mount(VirtualDom::new(samples), io::sink(), options)?;
    let mut snapshots = vec![app.frame.plain()];
    for _ in &WIDTHS[1..] {
        app.input(Input::Key(Key::press(KeyCode::Enter)))?;
        snapshots.push(app.frame.plain());
    }
    app.unmount()?;
    print!("{}", snapshots.join("\0"));
    Ok(())
}
