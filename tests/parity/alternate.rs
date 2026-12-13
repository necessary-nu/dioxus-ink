use dioxus_tui::prelude::*;
use std::io::{self, Write};

fn panel() -> Element {
    let app = use_app();
    let stdout = use_stdout();
    use_drop(move || {
        stdout.write("redraw\n");
        stdout.write_raw("direct\n");
        app.log("cleanup");
    });
    rsx! { text { "working" } }
}

pub(super) fn run() -> io::Result<()> {
    for (index, (stdout_is_tty, interactive)) in
        [(true, true), (false, true), (false, false), (true, false)]
            .into_iter()
            .enumerate()
    {
        if index != 0 {
            io::stdout().write_all(&[1])?;
        }
        let host = Renderer::mount(
            VirtualDom::new(panel),
            io::stdout(),
            Options {
                columns: 20,
                alternate_screen: true,
                interactive,
                stdout_is_tty,
                ..Options::default()
            },
        )?;
        io::stdout().write_all(&[0])?;
        host.unmount()?;
    }
    Ok(())
}
