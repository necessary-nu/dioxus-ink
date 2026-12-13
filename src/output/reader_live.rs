use super::{Options, Output};
use crate::text::wrap_spoken;
use std::io::{self, Write};

impl Options {
    pub(super) fn live_reader(self) -> bool {
        self.interactive && self.screen_reader && !self.debug
    }
}

impl<W: Write> Output<W> {
    pub(super) fn erase_reader(&self, out: &mut String) {
        for row in 0..self.live.len() {
            if row > 0 {
                out.push_str("\x1b[1A");
            }
            out.push_str("\x1b[2K");
        }
        if !self.live.is_empty() {
            out.push_str("\x1b[G");
        }
    }

    // [spec:dtui:req:ink.access.live]
    pub(super) fn present_reader(&mut self, lines: Vec<String>, permanent: &str) -> io::Result<()> {
        let mut wrapped = wrap_spoken(lines, self.options.columns);
        // An empty replacement still leaves the cursor on a row. An untouched screen does not.
        if wrapped.is_empty() && (!self.live.is_empty() || !permanent.is_empty()) {
            wrapped.push(String::new());
        }
        if self.viewport.unmounting && permanent.is_empty() && self.clear.matches_reader(&wrapped) {
            return Ok(());
        }
        self.clear.reset();
        if permanent.is_empty() && self.live == wrapped {
            return Ok(());
        }
        let mut out = String::new();
        self.erase_reader(&mut out);
        out.push_str(permanent);
        out.push_str(&wrapped.join("\n"));
        self.writer.write_all(out.as_bytes())?;
        if self.options.alternate_screen {
            self.history.push_str(permanent);
        }
        self.live = wrapped;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // [spec:dtui:req:ink.access.live/test]
    #[test]
    fn spoken_changes_own_the_cursor_and_wrapped_rows() -> Result<(), String> {
        struct Trace {
            initial: String,
            repeated: String,
            changed: String,
        }

        fn capture(columns: usize, incremental: bool) -> Trace {
            let options = Options {
                interactive: true,
                screen_reader: true,
                incremental,
                columns,
                ..Options::default()
            };
            let mut out = Output::new(Vec::new(), options).unwrap();
            let mut send = |value: &str, x| {
                let lines = value.split('\n').map(str::to_owned).collect();
                out.present(lines, Some((x, 0)), "").unwrap();
                String::from_utf8(std::mem::take(&mut out.writer)).unwrap()
            };
            Trace {
                initial: send("one two 界abc\n123456789", 0),
                repeated: send("one two \n界abc\n12345678\n9", 1),
                changed: send("ok", 2),
            }
        }

        fn verify(
            Trace {
                initial,
                repeated,
                changed,
            }: Trace,
        ) -> Result<(), String> {
            if initial != "\x1b[?2026hone two \n界abc\n12345678\n9\x1b[?2026l" {
                return Err(format!("wrong wrapping {initial:?}"));
            }
            if repeated != "\x1b[?2026h\x1b[?2026l" {
                return Err(format!("cursor-only change wrote {repeated:?}"));
            }
            if changed
                != format!(
                    "\x1b[?2026h{}\x1b[2K\x1b[Gok\x1b[?2026l",
                    "\x1b[2K\x1b[1A".repeat(3)
                )
            {
                return Err(format!("wrong replacement {changed:?}"));
            }
            Ok(())
        }

        for incremental in [false, true] {
            verify(capture(8, incremental))?;
        }
        Ok(())
    }
}
