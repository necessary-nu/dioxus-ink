use super::Renderer;
use crate::input::{
    DecodedEvent, Input, InputParser, PENDING_ESCAPE_DELAY, decode_event_with_mouse, decode_key,
};
use dioxus_core::prelude::ReadableExt;
use std::{
    io::{self, Read, Write},
    time::Duration,
};

pub(super) struct Reader {
    input: Option<Box<dyn Read>>,
    pending: Vec<u8>,
}

impl Reader {
    pub(super) fn new(input: impl Read + 'static) -> Self {
        Self {
            input: Some(Box::new(input)),
            pending: Vec::new(),
        }
    }

    pub(super) fn release(&mut self) {
        self.input = None;
        self.pending.clear();
    }

    pub(super) fn next_chunk(
        &mut self,
        mut on_bytes: impl FnMut(&[u8]),
    ) -> io::Result<Option<String>> {
        let Some(input) = self.input.as_mut() else {
            return Ok(None);
        };
        let mut buffer = [0u8; 4096];
        loop {
            let count = input.read(&mut buffer)?;
            if count == 0 {
                if self.pending.is_empty() {
                    return Ok(None);
                }
                self.pending.clear();
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            on_bytes(&buffer[..count]);
            self.pending.extend_from_slice(&buffer[..count]);
            // Preserve a trailing incomplete UTF-8 scalar across chunk boundaries and WouldBlock.
            match std::str::from_utf8(&self.pending) {
                Ok(text) => {
                    let chunk = text.to_owned();
                    self.pending.clear();
                    return Ok(Some(chunk));
                }
                Err(error) if error.error_len().is_none() => {
                    let valid = error.valid_up_to();
                    if valid > 0 {
                        let chunk = String::from_utf8(self.pending.drain(..valid).collect())
                            .expect("valid_up_to is a UTF-8 boundary");
                        return Ok(Some(chunk));
                    }
                }
                Err(error) => {
                    self.pending.clear();
                    return Err(io::Error::new(io::ErrorKind::InvalidData, error));
                }
            }
        }
    }
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pending.is_empty() {
            return match self.input.as_mut() {
                Some(input) => input.read(buf),
                None => Ok(0),
            };
        }
        let count = self.pending.len().min(buf.len());
        buf[..count].copy_from_slice(&self.pending[..count]);
        self.pending.drain(..count);
        Ok(count)
    }
}

#[derive(Default)]
pub(super) struct InputDecoder {
    parser: InputParser,
    flush_at: Option<Duration>,
}

impl InputDecoder {
    #[cfg(test)]
    pub(super) fn push(&mut self, chunk: &str, now: Duration) -> Vec<DecodedEvent> {
        self.push_with_mouse(chunk, now, false)
    }

    pub(super) fn push_with_mouse(
        &mut self,
        chunk: &str,
        now: Duration,
        mouse_active: bool,
    ) -> Vec<DecodedEvent> {
        self.flush_at = None;
        let events = self
            .parser
            .push(chunk)
            .into_iter()
            .map(|event| decode_event_with_mouse(event, mouse_active))
            .collect();
        if self.parser.has_pending_escape() {
            self.flush_at = Some(now.saturating_add(PENDING_ESCAPE_DELAY));
        }
        events
    }

    pub(super) fn flush_if_due(&mut self, now: Duration) -> Option<Input> {
        if self.flush_at.is_some_and(|due| now >= due) {
            return self.flush_now();
        }
        None
    }

    pub(super) fn flush_now(&mut self) -> Option<Input> {
        self.flush_at = None;
        self.parser
            .flush_pending_escape()
            .filter(|sequence| !sequence.is_empty())
            .map(|sequence| Input::Key(decode_key(&sequence)))
    }

    pub(super) fn next_flush(&self) -> Option<Duration> {
        self.flush_at
    }

    pub(super) fn reset(&mut self) {
        self.parser.reset();
        self.flush_at = None;
    }
}

impl<W: Write> Renderer<W> {
    /// Read one raw chunk, buffering incomplete escapes and filtering terminal replies.
    /// Returns false at EOF or after an exit request.
    // [spec:dtui:req:ink.input.chunks]
    // [spec:dtui:req:ink.input.priority]
    pub fn read_input(&mut self) -> io::Result<bool> {
        if self.exited() || self.is_suspended() {
            return Ok(false);
        }
        let Some(chunk) = self.stdin.next_chunk()? else {
            return Ok(false);
        };
        let now = self.frames.now();
        let mut dispatched = false;
        let _priority = super::priority::enter(super::EventPriority::Discrete);
        let mouse_active = crate::input::mouse_active(&self.dom);
        for event in self
            .input_decoder
            .push_with_mouse(&chunk, now, mouse_active)
        {
            if self.exited() {
                break;
            }
            match event {
                DecodedEvent::Input(input) => {
                    self.dispatch_session_input(input);
                    dispatched = true;
                }
                DecodedEvent::KittyQueryReply => {
                    self.output.handle_kitty_query_reply(now)?;
                }
                DecodedEvent::Discarded => {}
            }
        }
        if dispatched && self.app.concurrent.peek().is_mounted() {
            self.update_with_effects(super::Update::Scheduled, true)?;
        }
        Ok(true)
    }

    /// Elapsed time since mount when a buffered incomplete escape sequence will flush.
    pub fn next_input_flush(&self) -> Option<Duration> {
        self.input_decoder.next_flush()
    }

    /// Returns false when no incomplete escape is buffered or after an exit request.
    pub fn flush_pending_input(&mut self) -> io::Result<bool> {
        if self.exited() || self.is_suspended() {
            self.input_decoder.reset();
            return Ok(false);
        }
        let Some(input) = self.input_decoder.flush_now() else {
            return Ok(false);
        };
        self.input(input)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    #[test]
    fn incomplete_input_preserves_bytes_until_retry_or_eof() {
        struct Pause(bool);
        impl Read for Pause {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                if std::mem::take(&mut self.0) {
                    return Err(io::ErrorKind::WouldBlock.into());
                }
                Ok(0)
            }
        }
        let chunks = (&b"\xc3"[..]).chain(Pause(true)).chain(&b"\xa9\xe2"[..]);
        let mut reader = Reader::new(chunks);
        assert_eq!(
            reader.next_chunk(|_| {}).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(reader.next_chunk(|_| {}).unwrap().as_deref(), Some("é"));
        assert_eq!(
            reader.next_chunk(|_| {}).unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
        assert!(reader.next_chunk(|_| {}).unwrap().is_none());
    }

    #[test]
    fn stream_input_respects_exit_before_another_read() {
        fn empty() -> Element {
            rsx! {}
        }
        let mut session = Renderer::mount_with_streams(
            VirtualDom::new(empty),
            io::sink(),
            &b"\x03x"[..],
            io::sink(),
            Options::default(),
        )
        .unwrap();
        assert!(session.read_input().unwrap());
        assert!(session.exited());
        assert!(!session.read_input().unwrap());
        assert_eq!(session.unmount().unwrap(), 0);
    }

    #[test]
    fn classifies_kitty_and_terminal_replies() {
        let mut decoder = InputDecoder::default();
        let events = decoder.push(
            "ab\x1b[?0u\x1b[?31u\x1b[?62;22c\x1b[>0;276;0c\x1b[12;34R\x1b[I\x1b[O\x1b[<0;1;2M\x1b[?2026;1$y\x1bOZcd",
            Duration::ZERO,
        );
        assert_eq!(
            events,
            vec![
                DecodedEvent::Input(Input::Key(Key::press(KeyCode::Text("ab".into())))),
                DecodedEvent::KittyQueryReply,
                DecodedEvent::KittyQueryReply,
                DecodedEvent::Discarded,
                DecodedEvent::Discarded,
                DecodedEvent::Discarded,
                DecodedEvent::Discarded,
                DecodedEvent::Discarded,
                DecodedEvent::Discarded,
                DecodedEvent::Discarded,
                DecodedEvent::Discarded,
                DecodedEvent::Input(Input::Key(Key::press(KeyCode::Text("cd".into())))),
            ]
        );
    }
}
