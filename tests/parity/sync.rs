use dioxus_tui::prelude::*;
use std::io::{self, Write};

fn panel() -> Element {
    let mut name = use_signal(|| "first");
    let stdout = use_stdout();
    use_input(true, move |key| match key.code {
        KeyCode::Enter => name.set("second"),
        _ => stdout.write("notice\n"),
    });
    rsx! { text { "{name}" } }
}

pub(super) fn run() -> io::Result<()> {
    for (interactive, capability, debug) in [
        (true, Some(true), false),
        (true, Some(false), false),
        (false, Some(true), false),
        (true, None, false),
        (true, Some(true), true),
    ] {
        let mut host = Renderer::mount(
            VirtualDom::new(panel),
            io::stdout(),
            Options {
                interactive,
                stdout_is_tty: capability.unwrap_or(false),
                debug,
                max_fps: 0,
                ..Options::default()
            },
        )?;
        io::stdout().write_all(&[0])?;
        host.render()?;
        for key in [KeyCode::Enter, KeyCode::Char('w')] {
            io::stdout().write_all(&[0])?;
            host.input(Input::Key(Key::press(key)))?;
        }
        io::stdout().write_all(&[0])?;
        host.unmount()?;
        io::stdout().write_all(&[1])?;
    }
    Ok(())
}
