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
    for (interactive, capability) in [
        (true, Some(true)),
        (true, Some(false)),
        (false, Some(true)),
        (true, None),
    ] {
        let mut host = Renderer::mount(
            VirtualDom::new(panel),
            io::stdout(),
            Options {
                interactive,
                stdout_is_tty: capability.unwrap_or(false),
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
