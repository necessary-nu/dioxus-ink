use dioxus_ink::prelude::*;
use std::io::{self, Write};

pub fn run() -> io::Result<()> {
    let apps: [fn() -> Element; 7] = [
        || rsx! { row { gap: 2, text { "L" } text {} text { "R" } } },
        || rsx! { row { gap: 2, text { "L" } text { "" } text { "R" } } },
        || rsx! { row { gap: 2, text { "L" } "" text { "R" } } },
        || {
            let (zero, answer) = (0, 42);
            rsx! { row { gap: 2, text { "L" } text { "{zero}" text { "{answer}" } } text { "R" } } }
        },
        || rsx! { row { "raw" } },
        || rsx! { " " },
        || rsx! { text { "x" text { row { text { "bad" } } } } },
    ];
    let results = apps.map(|app| {
        match Renderer::mount(VirtualDom::new(app), io::sink(), Options::default()) {
            Ok(renderer) => renderer.frame.plain(),
            Err(error) if error.kind() == io::ErrorKind::InvalidInput => error.to_string(),
            Err(error) => panic!("unexpected mount failure: {error}"),
        }
    });
    io::stdout().write_all(results.join("\0").as_bytes())
}
