use super::{App, Output, use_app};
use dioxus_core::prelude::*;
use std::io::{self, Write};

#[derive(Clone, Copy)]
pub(crate) enum Channel {
    Stdout,
    Stderr,
}

pub(super) enum Message {
    Log(String),
    Error(String),
    Bytes {
        channel: Channel,
        data: Vec<u8>,
        restore: bool,
    },
}

/// A handle to a mounted session's configured writer. Writes are delivered
/// in order during the next host update. I/O errors surface on that update.
#[derive(Clone, Copy)]
pub struct OutputStream {
    app: App,
    channel: Channel,
}

pub fn use_stdout() -> OutputStream {
    OutputStream {
        app: use_app(),
        channel: Channel::Stdout,
    }
}

pub fn use_stderr() -> OutputStream {
    OutputStream {
        app: use_app(),
        channel: Channel::Stderr,
    }
}

impl OutputStream {
    /// Subscribe to the live viewport's column and row counts.
    pub fn size(self) -> (usize, usize) {
        *self.app.size.read()
    }

    /// Write the supplied bytes above the live view without adding a newline.
    pub fn write(self, data: impl AsRef<[u8]>) {
        self.enqueue(data.as_ref(), true);
    }

    /// Write directly to the configured stream without clearing or restoring the view.
    pub fn write_raw(self, data: impl AsRef<[u8]>) {
        self.enqueue(data.as_ref(), false);
    }

    fn enqueue(self, data: &[u8], restore: bool) {
        self.app.enqueue(Message::Bytes {
            channel: self.channel,
            data: data.to_owned(),
            restore,
        });
    }
}

pub(super) enum Delivery {
    Live,
    Cleanup,
}

impl Delivery {
    pub(super) fn send(
        self,
        output: &mut Output<impl Write>,
        stderr: &mut dyn Write,
        messages: Vec<Message>,
    ) -> io::Result<()> {
        let live = matches!(self, Self::Live);
        if !live {
            for message in messages {
                match message {
                    Message::Log(message) => {
                        let _ = output.write_log(&message);
                    }
                    Message::Error(message) => {
                        let _ = writeln!(stderr, "{message}").and_then(|_| stderr.flush());
                    }
                    // A live-aware write would repaint the disposed view over cleanup logs.
                    Message::Bytes { restore: true, .. } => {}
                    Message::Bytes {
                        channel,
                        data,
                        restore,
                    } => {
                        let _ = output.external(channel, &data, restore, stderr);
                    }
                }
            }
            return Ok(());
        }
        for message in messages {
            match message {
                Message::Log(message) => output.log(&message)?,
                Message::Error(message) => {
                    output.clear()?;
                    writeln!(stderr, "{message}")?;
                    stderr.flush()?;
                }
                Message::Bytes {
                    channel,
                    data,
                    restore,
                } => output.external(channel, &data, restore, stderr)?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use std::{cell::Cell, rc::Rc};

    // [spec:dtui:req:ink.host.alternate/test]
    #[test]
    fn cleanup_precedes_primary_buffer_restore() -> Result<(), String> {
        fn view() -> Element {
            let app = use_app();
            let out = use_stdout();
            use_drop(move || {
                app.log("bye");
                out.write("redraw");
                out.write_raw("last");
            });
            rsx! { text { "view" } }
        }

        fn trace(tty: bool, interactive: bool) -> String {
            let options = Options {
                alternate_screen: true,
                stdout_is_tty: tty,
                interactive,
                screen_reader: false,
                ..Options::default()
            };
            let mut bytes = vec![];
            let host = Renderer::mount(VirtualDom::new(view), &mut bytes, options).unwrap();
            host.unmount().unwrap();
            String::from_utf8(bytes).unwrap()
        }

        struct Buffers {
            screen: String,
            primary: [String; 3],
        }

        fn capture() -> Buffers {
            Buffers {
                screen: trace(true, true),
                primary: [trace(true, false), trace(false, true), trace(false, false)],
            }
        }

        fn check(Buffers { screen, primary }: Buffers) -> Result<(), String> {
            if !screen.starts_with("\x1b[?1049h\x1b[?25l")
                || !screen.ends_with("bye\r\nlast\x1b[?1049l\x1b[?25h")
                || screen.contains("redraw")
            {
                return Err(format!("alternate teardown {screen:?}"));
            }
            for bytes in primary {
                if bytes.contains("\x1b[?1049") || !bytes.contains("bye") || !bytes.contains("view")
                {
                    return Err(format!("primary output {bytes:?}"));
                }
            }
            Ok(())
        }
        check(capture())
    }

    #[test]
    fn unmount_flushes_writes_queued_between_host_updates() {
        fn panel(output: Rc<Cell<Option<OutputStream>>>) -> Element {
            output.set(Some(use_stdout()));
            rsx! { text { "end" } }
        }
        let output = Rc::new(Cell::new(None));
        let dom = VirtualDom::new_with_props(panel, output.clone());
        let mut bytes = vec![];
        let host = Renderer::mount(dom, &mut bytes, Options::default()).unwrap();
        let handle = output.take().unwrap();
        handle.write("hello ");
        handle.write_raw("world\n");
        host.unmount().unwrap();
        handle.write("late");
        assert_eq!(bytes, b"hello world\nend\n");
    }
}
