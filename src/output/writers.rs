use super::Output;
use crate::runtime::Channel;
use std::io::{self, Write};

impl<W: Write> Output<W> {
    // [spec:dtui:req:ink.host.pipe]
    fn pipe_final_frame(&self) -> Vec<u8> {
        let mut text = self.live.join("\n");
        text.push('\n');
        text.into_bytes()
    }

    fn push_mode_teardown(&mut self) {
        self.push_graphics_teardown();
        if self.mouse {
            self.mouse = false;
            self.shutdown_steps
                .push_back(b"\x1b[?1006l\x1b[?1003l\x1b[?1002l\x1b[?1000l".to_vec());
        }
        if self.paste {
            self.paste = false;
            self.shutdown_steps.push_back(b"\x1b[?2004l".to_vec());
        }
    }

    // [spec:dtui:req:ink.host.cleanup]
    pub(crate) fn prepare_shutdown(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        self.kitty.cancel_probe();
        let mut kitty_pop = String::new();
        self.kitty.pop(&mut kitty_pop);
        let kitty_bytes = (!kitty_pop.is_empty()).then(|| kitty_pop.into_bytes());
        if self.options.debug && !self.options.interactive {
            self.push_mode_teardown();
            if let Some(pop) = kitty_bytes {
                self.shutdown_steps.push_back(pop);
            }
            self.shutdown_steps.push_back(b"\n".to_vec());
        } else if self.options.interactive {
            if !self.options.debug && !self.options.live_reader() {
                let mut ret = String::new();
                self.return_cursor_to_bottom(&mut ret);
                if !ret.is_empty() {
                    self.shutdown_steps.push_back(ret.into_bytes());
                }
            }
            self.push_mode_teardown();
            if let Some(pop) = kitty_bytes {
                self.shutdown_steps.push_back(pop);
            }
            if self.options.alternate_screen {
                self.shutdown_steps.push_back(b"\x1b[?1049l".to_vec());
            }
            if self.options.stdout_is_tty {
                self.shutdown_steps.push_back(b"\x1b[?25h".to_vec());
            }
        } else {
            self.push_mode_teardown();
            if let Some(pop) = kitty_bytes {
                self.shutdown_steps.push_back(pop);
            }
            self.shutdown_steps.push_back(self.pipe_final_frame());
        }
        self.live.clear();
        self.clear.reset();
        self.cursor_row = 0;
        self.viewport.trailing_newline = false;
        self.viewport.displayed_cursor = None;
        self.shutdown_flush_pending = true;
    }

    // [spec:dtui:req:ink.host.cleanup]
    pub(crate) fn flush_shutdown(&mut self) -> io::Result<()> {
        let mut fatal_error: Option<io::Error> = None;
        while let Some(front) = self.shutdown_steps.front_mut() {
            if front.is_empty() {
                self.shutdown_steps.pop_front();
                continue;
            }
            match self.writer.write(front) {
                Ok(0) => {
                    fatal_error.get_or_insert_with(|| io::ErrorKind::WriteZero.into());
                    self.shutdown_steps.pop_front();
                }
                Ok(written) => {
                    front.drain(..written);
                    if front.is_empty() {
                        self.shutdown_steps.pop_front();
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    self.flush_pending = true;
                    return Err(error);
                }
                Err(error) => {
                    // Discard only the failing step so later restorations still run.
                    fatal_error.get_or_insert(error);
                    self.shutdown_steps.pop_front();
                }
            }
        }
        if self.shutdown_flush_pending {
            match self.writer.flush() {
                Ok(()) => {
                    self.shutdown_flush_pending = false;
                    self.flush_pending = false;
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    self.flush_pending = true;
                    return Err(error);
                }
                Err(error) => {
                    self.shutdown_flush_pending = false;
                    self.flush_pending = false;
                    fatal_error.get_or_insert(error);
                }
            }
        }
        if let Some(error) = fatal_error {
            return Err(error);
        }
        Ok(())
    }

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
            let lines = if output.live.is_empty() {
                output.clear.take_lines().unwrap_or_default()
            } else {
                output.live.clone()
            };
            output.erase_live()?;
            let result = send(output);
            let mut out = String::new();
            if output.options.live_reader() {
                out.push_str(&lines.join("\n"));
            } else if !lines.is_empty() {
                output.redraw(&mut out, &lines, output.cursor, false);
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
