use dioxus_tui::prelude::*;
use std::io;

const WIDTHS: [f64; 15] = [
    0., 0.001, 0.25, 0.5, 0.75, 1., 0., 0.25, 0.49, 0.5, 0.25, 0.25, 0., 0.1, 0.25,
];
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
    let width = WIDTHS[stage()];
    let step = match stage() {
        7..=10 => 6,
        12..=14 => 11,
        i => i,
    };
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

fn snapshots() -> io::Result<Vec<String>> {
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
    Ok(snapshots)
}

pub fn run() -> io::Result<()> {
    print!("{}", snapshots()?.join("\0"));
    Ok(())
}

#[test]
fn subcell_width_reuses_zero_until_text_changes() {
    let frames = snapshots().unwrap();
    let content = |step: usize| frames[step].split_once('\n').unwrap().1;
    for step in [7, 8, 10] {
        assert_eq!(content(step), content(6));
    }
    assert!(content(9).starts_with("wrap\nA\n界\n6\n"));
    assert!(content(11).starts_with("wrap\nA\n界\n1\n1\n"));
    assert!(content(11).contains("truncate\n…\nc\n\n…"));
    assert!(content(12).starts_with("wrap\nA\n界\n1\n1\n"));
    assert!(content(12).contains("truncate\n\n\n\n\n|\n…\n!"));
    assert_eq!(content(12), content(13));
    assert_eq!(content(11), content(14));
}
