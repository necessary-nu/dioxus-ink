use super::{App, Renderer, use_app};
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

    fn enqueue(mut self, data: &[u8], restore: bool) {
        if let Ok(mut requests) = self.app.requests.try_write() {
            requests.logs.push(Message::Bytes {
                channel: self.channel,
                data: data.to_owned(),
                restore,
            });
        }
    }
}

impl<W: Write> Renderer<W> {
    pub(super) fn write_messages(&mut self, messages: Vec<Message>) -> io::Result<()> {
        for message in messages {
            match message {
                Message::Log(message) => self.output.log(&message)?,
                Message::Error(message) => {
                    self.output.clear()?;
                    writeln!(self.stderr, "{message}")?;
                    self.stderr.flush()?;
                }
                Message::Bytes {
                    channel,
                    data,
                    restore,
                } => self
                    .output
                    .external(channel, &data, restore, &mut self.stderr)?,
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
