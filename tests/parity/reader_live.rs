use dioxus_tui::prelude::*;
use std::{
    cell::RefCell,
    io::{self, Write},
    rc::Rc,
    time::Duration,
};

fn reading() -> Element {
    let mut stage = use_signal(|| 0usize);
    use_input(true, move |_| stage += 1);
    use_cursor(Some((stage(), 0)));
    let message = match stage() {
        0 | 1 => "one two 界abc quick shift",
        2 => "go 1",
        3 => "go 2",
        4 => "abcdefghi 界a",
        5 => "",
        _ => "a\tb\nend",
    };
    rsx! { text { "{message}" } }
}

#[derive(Default, Clone)]
struct Tape(Rc<RefCell<Vec<u8>>>);

impl Write for Tape {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub fn run() -> io::Result<()> {
    let tape = Tape::default();
    let options = Options {
        interactive: true,
        screen_reader: true,
        columns: 20,
        rows: 24,
        max_fps: 1,
        ..Options::default()
    }
    .with_on_render(|_| {})
    .with_clock(|| Duration::ZERO);
    let mut app = Renderer::mount(VirtualDom::new(reading), tape.clone(), options)?;
    let mut chunks = Vec::new();
    let mut capture = || chunks.push(String::from_utf8(tape.0.take()).unwrap());
    let advance = Input::Key(Key::press(KeyCode::Enter));
    capture();
    app.render()?;
    capture();
    for _ in 1..=4 {
        app.input(advance.clone())?;
        capture();
    }
    for (columns, rows) in [(6, 24), (12, 24), (16, 24), (20, 24), (20, 8)] {
        app.resize(columns, rows)?;
        capture();
    }
    app.input(advance.clone())?;
    capture();
    app.render()?;
    capture();
    app.input(advance)?;
    capture();
    app.unmount()?;
    print!("{}", chunks.join("\0"));
    Ok(())
}
