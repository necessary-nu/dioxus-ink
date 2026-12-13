use super::Output;
use crate::runtime::Channel;
use std::io::{self, Write};

impl<W: Write> Output<W> {
    pub(crate) fn try_flush(&mut self) -> io::Result<()> {
        match self.writer.flush() {
            Ok(()) => {
                self.flush_pending = false;
                Ok(())
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                self.flush_pending = true;
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    pub fn flush(&mut self) -> io::Result<()> {
        if !self.active {
            self.flush_pending = false;
            return Ok(());
        }
        match self.writer.flush() {
            Ok(()) => {
                self.flush_pending = false;
                Ok(())
            }
            Err(error) => {
                if error.kind() == io::ErrorKind::WouldBlock {
                    self.flush_pending = true;
                }
                Err(error)
            }
        }
    }

    // [spec:dtui:req:ink.hooks.writers]
    pub(crate) fn external(
        &mut self,
        channel: Channel,
        data: &[u8],
        restore: bool,
        stderr: &mut dyn Write,
    ) -> io::Result<()> {
        if !self.active {
            return Ok(());
        }
        if restore && self.options.debug {
            return self.debug_write(channel, data, stderr);
        }
        let mut send = |output: &mut Self| match channel {
            Channel::Stdout => output
                .writer
                .write_all(data)
                .and_then(|_| output.try_flush()),
            Channel::Stderr => stderr.write_all(data).and_then(|_| stderr.flush()),
        };
        if !restore || !self.options.interactive {
            return send(self);
        }
        let result = self.synchronized(|output| {
            let lines = output.live.clone();
            output.clear()?;
            let result = send(output);
            let mut out = String::new();
            if output.options.live_reader() {
                out.push_str(&lines.join("\n"));
            } else if !lines.is_empty() {
                output.redraw(&mut out, &lines, output.cursor);
            }
            output.writer.write_all(out.as_bytes())?;
            output.live = lines;
            result
        });
        result.and(self.try_flush())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::Options;

    // [spec:dtui:req:ink.hooks.writers/test]
    #[test]
    fn component_bytes_stay_on_the_requested_stream() -> Result<(), String> {
        struct Transfer {
            expected: Vec<u8>,
            stdout: Vec<u8>,
            stderr: Vec<u8>,
            channel: Channel,
        }
        fn send(channel: Channel, restore: bool, data: &[u8]) -> Transfer {
            let mut out = Output::new(Vec::new(), Options::default()).unwrap();
            let mut stderr = Vec::new();
            out.external(channel, data, restore, &mut stderr).unwrap();
            Transfer {
                expected: data.into(),
                stdout: std::mem::take(&mut out.writer),
                stderr,
                channel,
            }
        }
        fn check(
            Transfer {
                expected,
                stdout,
                stderr,
                channel,
            }: Transfer,
        ) -> Result<(), String> {
            let (destination, other) = match channel {
                Channel::Stdout => (stdout, stderr),
                Channel::Stderr => (stderr, stdout),
            };
            if destination != expected || !other.is_empty() {
                return Err(format!(
                    "sent {expected:?}, received {destination:?}, leaked {other:?}"
                ));
            }
            Ok(())
        }
        for channel in [Channel::Stdout, Channel::Stderr] {
            check(send(channel, true, "é\r\npartial".as_bytes()))?;
            check(send(channel, false, &[0, 255, 1, 2]))?;
        }
        Ok(())
    }

    #[test]
    fn failed_stderr_restores_the_live_frame() {
        let options = Options {
            interactive: true,
            ..Options::default()
        };
        let mut output = Output::new(Vec::new(), options).unwrap();
        output
            .present(vec!["keep".into()], Some((1, 0)), "")
            .unwrap();
        output.writer.clear();
        let mut closed = &mut [][..];
        let error = output
            .external(Channel::Stderr, b"fail", true, &mut closed)
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::WriteZero);
        assert!(output.writer.windows(4).any(|s| s == b"keep"));
        assert!(output.writer.starts_with(b"\x1b[?2026h"));
        assert!(output.writer.ends_with(b"\x1b[?25h\x1b[?2026l"));
        assert_eq!(output.live, ["keep"]);
    }
}
