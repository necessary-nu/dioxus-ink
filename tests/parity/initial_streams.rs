use dioxus_ink::prelude::*;
use std::{
    cell::RefCell,
    io::{self, Write},
    rc::Rc,
};

#[derive(Clone, Default)]
struct Diagnostics(Rc<RefCell<Vec<u8>>>);

impl Write for Diagnostics {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn session(name: &'static str) -> Element {
    let app = use_app();
    use_hook(move || app.log_error(format!("{name} started")));
    let mut keys = use_signal(String::new);
    use_input(true, move |key| match &key.code {
        KeyCode::Char(ch) => keys.write().push(*ch),
        KeyCode::Text(text) => keys.write().push_str(text),
        _ => {}
    });
    rsx! { text { "{name} {keys}" } }
}

fn drive([a, b]: [&'static str; 2]) -> io::Result<[Vec<u8>; 4]> {
    let [first, second] = [Diagnostics::default(), Diagnostics::default()];
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut first_session = Renderer::mount_with_streams(
        VirtualDom::new_with_props(session, "left"),
        &mut left,
        a.as_bytes(),
        first.clone(),
        Options::default(),
    )?;
    let mut second_session = Renderer::mount_with_streams(
        VirtualDom::new_with_props(session, "right"),
        &mut right,
        b.as_bytes(),
        second.clone(),
        Options::default(),
    )?;
    let first_start = first.0.take();
    let second_start = second.0.take();
    loop {
        let read_first = first_session.read_input()?;
        let read_second = second_session.read_input()?;
        if !read_first && !read_second {
            break;
        }
    }
    second_session.unmount()?;
    first_session.unmount()?;
    Ok([first_start, second_start, left, right])
}

pub(super) fn run() -> io::Result<()> {
    let bytes = drive(["aé", "x界"])?;
    io::stdout().write_all(&bytes.join(&0))
}

// [spec:dtui:req:ink.runtime.streams/test]
#[test]
fn sessions_route_input_and_startup_diagnostics() -> Result<(), String> {
    struct Captures {
        startup: [Vec<u8>; 2],
        frames: [Vec<u8>; 2],
    }

    fn capture(inputs: [&'static str; 2]) -> Captures {
        let [a, b, left, right] = drive(inputs).unwrap();
        Captures {
            startup: [a, b],
            frames: [left, right],
        }
    }

    fn check(Captures { startup, frames }: Captures) -> Result<(), String> {
        if startup != [b"left started\n".as_slice(), b"right started\n"] {
            return Err(format!("wrong startup destinations {startup:?}"));
        }
        if frames != ["left aé\n".as_bytes(), "right x界z\n".as_bytes()] {
            return Err(format!("wrong input destinations {frames:?}"));
        }
        Ok(())
    }
    check(capture(["aé", "x界z"]))
}
