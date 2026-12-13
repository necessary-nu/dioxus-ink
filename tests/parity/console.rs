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

#[derive(Clone, Copy)]
struct Case {
    interactive: bool,
    patch_console: bool,
    debug: bool,
    screen_reader: bool,
    alternate_screen: bool,
}

#[component]
fn Panel(cursor: bool) -> Element {
    use_cursor(cursor.then_some((1, 0)));
    use_drop(|| {
        console_log("cleanup-out");
        console_error("cleanup-err");
    });
    rsx! { text { "live" } }
}

fn drive(case: Case) -> io::Result<Vec<u8>> {
    let prior = Rc::new(RefCell::new(Vec::<String>::new()));
    let sink = prior.clone();
    let result = with_console_sink(
        move |stream, data| {
            let tag = match stream {
                ConsoleStream::Stdout => "out",
                ConsoleStream::Stderr => "err",
            };
            sink.borrow_mut()
                .push(format!("{tag}:{}", String::from_utf8_lossy(data)));
        },
        || -> io::Result<Vec<Vec<u8>>> {
            console_log("before-out");
            console_error("before-err");

            let (out, err) = (Pipe::default(), Pipe::default());
            let mut parts = Vec::new();
            let mut capture = || {
                parts.push(out.0.take());
                parts.push(err.0.take());
            };
            let options = Options {
                columns: 20,
                rows: 24,
                interactive: case.interactive,
                stdout_is_tty: true,
                patch_console: case.patch_console,
                debug: case.debug,
                screen_reader: case.screen_reader,
                alternate_screen: case.alternate_screen,
                ..Options::default()
            };
            let dom = VirtualDom::new_with_props(
                Panel,
                PanelProps {
                    cursor: !case.screen_reader && !case.debug,
                },
            );
            let mut renderer =
                Renderer::mount_with_streams(dom, out.clone(), io::empty(), err.clone(), options)?;
            capture();

            console_log("std-line");
            console_info("info-line");
            console_error("err-line");
            console_warn("warn-line");
            console_error("The above error occurred in <Panel>");
            renderer.wait_until_render_flush()?;
            capture();

            renderer.unmount()?;
            capture();

            console_log("after-out");
            console_error("after-err");
            capture();

            Ok(parts)
        },
    )?;

    let mut parts = result;
    parts.push(prior.take().join("\x02").into_bytes());
    Ok(parts.join(&0))
}

pub(super) fn run() -> io::Result<()> {
    let cases = [
        Case {
            interactive: true,
            patch_console: true,
            debug: false,
            screen_reader: false,
            alternate_screen: false,
        },
        Case {
            interactive: false,
            patch_console: true,
            debug: false,
            screen_reader: false,
            alternate_screen: false,
        },
        Case {
            interactive: true,
            patch_console: false,
            debug: false,
            screen_reader: false,
            alternate_screen: false,
        },
        Case {
            interactive: true,
            patch_console: true,
            debug: true,
            screen_reader: false,
            alternate_screen: false,
        },
        Case {
            interactive: false,
            patch_console: true,
            debug: true,
            screen_reader: false,
            alternate_screen: false,
        },
        Case {
            interactive: true,
            patch_console: true,
            debug: false,
            screen_reader: true,
            alternate_screen: false,
        },
        Case {
            interactive: true,
            patch_console: true,
            debug: false,
            screen_reader: false,
            alternate_screen: true,
        },
    ];
    let mut encoded = Vec::new();
    for case in cases {
        encoded.push(drive(case)?);
    }
    io::stdout().write_all(&encoded.join(&1))
}
