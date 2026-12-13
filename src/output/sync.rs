use super::Output;
use std::io::{self, Write};

const BEGIN: &[u8] = b"\x1b[?2026h";
const END: &[u8] = b"\x1b[?2026l";

impl<W: Write> Output<W> {
    // [spec:dtui:req:ink.host.sync]
    pub(super) fn synchronized(
        &mut self,
        write: impl FnOnce(&mut Self) -> io::Result<()>,
    ) -> io::Result<()> {
        if !self.options.interactive || !self.options.stdout_is_tty || self.options.debug {
            return write(self);
        }
        self.writer.write_all(BEGIN)?;
        // Even a failed repaint must release the terminal's pending update.
        let result = write(self);
        result.and(self.writer.write_all(END))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::Options;

    // [spec:dtui:req:ink.host.sync/test]
    #[test]
    fn terminal_frames_are_atomic_even_on_failure() -> Result<(), String> {
        struct Frames {
            writes: String,
            error: io::ErrorKind,
        }

        fn capture(incremental: bool) -> Frames {
            let options = Options {
                incremental,
                interactive: true,
                screen_reader: false,
                ..Options::default()
            };
            let mut output = Output::new(Vec::new(), options).unwrap();
            output.writer.clear();
            for value in ["old", "old", "new"] {
                output.present(vec![value.into()], None, "").unwrap();
            }
            let error = output
                .synchronized(|_| Err(io::ErrorKind::BrokenPipe.into()))
                .unwrap_err();
            Frames {
                writes: String::from_utf8(std::mem::take(&mut output.writer)).unwrap(),
                error: error.kind(),
            }
        }

        fn check(Frames { writes, error }: Frames) -> Result<(), String> {
            let frames: Vec<_> = writes.split_terminator("\x1b[?2026l").collect();
            if frames.len() != 3
                || frames.iter().any(|s| !s.starts_with("\x1b[?2026h"))
                || !frames[0].contains("old")
                || !frames[1].contains("new")
                || frames[2] != "\x1b[?2026h"
                || error != io::ErrorKind::BrokenPipe
            {
                return Err(format!("unexpected frames {writes:?}, error {error:?}"));
            }
            Ok(())
        }
        check(capture(false))?;
        check(capture(true))
    }
}
