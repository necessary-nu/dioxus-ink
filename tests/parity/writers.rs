use dioxus_tui::prelude::*;
use std::{
    cell::RefCell,
    io::{self, Write},
    rc::Rc,
};

#[derive(Default, Clone)]
struct Pipe(Rc<RefCell<Vec<u8>>>);

impl Write for Pipe {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn panel() -> Element {
    let output = use_stdout();
    let errors = use_stderr();
    let (columns, rows) = output.size();
    use_cursor(Some((2, 0)));
    use_input(true, move |key| match key.code {
        KeyCode::Char('a') => output.write("α"),
        KeyCode::Char('b') => errors.write("warn"),
        KeyCode::Char('c') => {
            output.write("first\nsecond\n");
            errors.write("ing\n");
        }
        KeyCode::Char('d') => {
            errors.write("note\n");
            output.write("\x1b[34mblue\x1b[39m\n");
        }
        KeyCode::Char('e') => {
            output.write_raw("direct");
            errors.write_raw("raw");
        }
        _ => {}
    });
    rsx! { text { "live {columns}x{rows}" } }
}

fn drive(interactive: bool) -> io::Result<Vec<u8>> {
    let (out, err) = (Pipe::default(), Pipe::default());
    let mut parts = Vec::new();
    let mut capture = || {
        parts.push(out.0.take());
        parts.push(err.0.take());
    };
    let options = Options {
        columns: 20,
        interactive,
        screen_reader: false,
        ..Options::default()
    };
    let mut renderer = Renderer::mount_with_streams(
        VirtualDom::new(panel),
        out.clone(),
        io::empty(),
        err.clone(),
        options,
    )?;
    capture();
    for ch in if interactive { "abc-d" } else { "abc-de" }.chars() {
        if ch == '-' {
            renderer.resize(18, 11)?;
        } else {
            renderer.input(Input::Key(Key::press(KeyCode::Char(ch))))?;
        }
        capture();
    }
    renderer.unmount()?;
    capture();
    Ok(parts.join(&0))
}

pub(super) fn run() -> io::Result<()> {
    io::stdout().write_all(&[drive(false)?, drive(true)?].join(&1))
}
