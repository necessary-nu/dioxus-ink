use super::{Input, Key, KeyCode, Renderer};
use std::io::{self, BufReader, Bytes, Read, Write};

pub(super) struct Reader {
    bytes: Bytes<BufReader<Box<dyn Read>>>,
    pending: Vec<u8>,
}

impl Reader {
    pub(super) fn new(input: impl Read + 'static) -> Self {
        Self {
            bytes: BufReader::new(Box::new(input) as Box<dyn Read>).bytes(),
            pending: Vec::new(),
        }
    }

    fn next_char(&mut self) -> io::Result<Option<char>> {
        // Preserve a partial UTF-8 scalar across WouldBlock errors.
        for byte in &mut self.bytes {
            self.pending.push(byte?);
            match std::str::from_utf8(&self.pending) {
                Ok(text) => {
                    let ch = text.chars().next();
                    self.pending.clear();
                    return Ok(ch);
                }
                Err(error) if error.error_len().is_none() => continue,
                Err(error) => {
                    self.pending.clear();
                    return Err(io::Error::new(io::ErrorKind::InvalidData, error));
                }
            }
        }
        if self.pending.is_empty() {
            Ok(None)
        } else {
            self.pending.clear();
            Err(io::ErrorKind::UnexpectedEof.into())
        }
    }
}

fn key_for(ch: char) -> Key {
    let code = match ch {
        '\r' | '\n' => KeyCode::Enter,
        '\t' => KeyCode::Tab,
        '\x1b' => KeyCode::Escape,
        '\x08' | '\x7f' => KeyCode::Backspace,
        '\x01'..='\x1a' => {
            let mut key = Key::press(KeyCode::Char((ch as u8 + b'a' - 1) as char));
            key.ctrl = true;
            return key;
        }
        _ => KeyCode::Char(ch),
    };
    let mut key = Key::press(code);
    key.shift = ch.is_ascii_uppercase();
    key
}

impl<W: Write> Renderer<W> {
    /// Read and dispatch one UTF-8 character or ASCII control key from this session.
    /// This may block on the reader. Returns false at EOF or after an exit request.
    /// For decoded terminal sequences and pastes, use [Self::input].
    pub fn read_input(&mut self) -> io::Result<bool> {
        if self.exited() {
            return Ok(false);
        }
        let Some(ch) = self.stdin.next_char()? else {
            return Ok(false);
        };
        self.input(Input::Key(key_for(ch)))?;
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
            reader.next_char().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(reader.next_char().unwrap(), Some('é'));
        assert_eq!(
            reader.next_char().unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
        assert!(reader.next_char().unwrap().is_none());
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
}
