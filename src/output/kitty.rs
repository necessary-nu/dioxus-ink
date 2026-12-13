use super::{Options, Output};
use crate::input::{KITTY_QUERY_TIMEOUT, KittyFlags, KittyKeyboardMode, KittyKeyboardOptions};
use std::{
    io::{self, Write},
    time::Duration,
};

const KITTY_QUERY: &[u8] = b"\x1b[?u";
const KITTY_POP: &str = "\x1b[<u";

#[derive(Debug, Clone, Copy)]
struct PendingProbe {
    flags: KittyFlags,
    deadline: Duration,
}

#[derive(Debug, Default)]
pub(crate) struct KittyProtocol {
    pending: Option<PendingProbe>,
    active: bool,
    negotiated_flags: Option<KittyFlags>,
}

// [spec:dtui:req:ink.input.kitty-mode]
impl KittyProtocol {
    pub(crate) fn init(
        &mut self,
        writer: &mut impl Write,
        config: Option<KittyKeyboardOptions>,
        interactive: bool,
        stdin_is_tty: bool,
        stdout_is_tty: bool,
        now: Duration,
    ) -> io::Result<()> {
        let Some(config) = config else {
            return Ok(());
        };
        match config.mode {
            KittyKeyboardMode::Disabled => Ok(()),
            KittyKeyboardMode::Enabled => {
                if stdin_is_tty && stdout_is_tty {
                    self.enable(writer, config.flags)?;
                }
                Ok(())
            }
            KittyKeyboardMode::Auto => {
                if !interactive || !stdin_is_tty || !stdout_is_tty {
                    return Ok(());
                }
                self.pending = Some(PendingProbe {
                    flags: config.flags,
                    deadline: now.saturating_add(KITTY_QUERY_TIMEOUT),
                });
                writer.write_all(KITTY_QUERY)
            }
        }
    }

    pub(crate) fn handle_query_reply(
        &mut self,
        writer: &mut impl Write,
        now: Duration,
    ) -> io::Result<bool> {
        let Some(probe) = self.pending.take() else {
            return Ok(false);
        };
        if now >= probe.deadline {
            return Ok(false);
        }
        self.enable(writer, probe.flags)?;
        Ok(true)
    }

    pub(crate) fn expire_probe(&mut self, now: Duration) {
        if self.pending.is_some_and(|probe| now >= probe.deadline) {
            self.pending = None;
        }
    }

    pub(crate) fn cancel_probe(&mut self) {
        self.pending = None;
    }

    pub(crate) fn next_timeout(&self) -> Option<Duration> {
        self.pending.map(|probe| probe.deadline)
    }

    pub(crate) fn is_active(&self) -> bool {
        self.active
    }

    pub(crate) fn pop(&mut self, out: &mut String) {
        if self.active {
            self.active = false;
            out.push_str(KITTY_POP);
        }
    }

    pub(crate) fn restore(&mut self, writer: &mut impl Write) -> io::Result<()> {
        if !self.active
            && let Some(flags) = self.negotiated_flags
        {
            self.enable(writer, flags)?;
        }
        Ok(())
    }

    fn enable(&mut self, writer: &mut impl Write, flags: KittyFlags) -> io::Result<()> {
        let sequence = format!("\x1b[>{}u", flags.wire_bits());
        writer.write_all(sequence.as_bytes())?;
        self.active = true;
        self.negotiated_flags = Some(flags);
        Ok(())
    }
}

impl Options {
    // [spec:dtui:req:ink.input.kitty-mode]
    pub fn with_kitty_keyboard(mut self, kitty: KittyKeyboardOptions) -> Self {
        self.kitty_keyboard = true;
        self.kitty_mode = kitty.mode;
        self.kitty_flags = kitty.flags;
        self
    }

    pub fn kitty_keyboard_options(self) -> Option<KittyKeyboardOptions> {
        self.kitty_keyboard.then_some(KittyKeyboardOptions {
            mode: self.kitty_mode,
            flags: self.kitty_flags,
        })
    }
}

impl<W: Write> Output<W> {
    pub(crate) fn handle_kitty_query_reply(&mut self, now: Duration) -> io::Result<bool> {
        if !self.active {
            return Ok(false);
        }
        if self.kitty.handle_query_reply(&mut self.writer, now)? {
            self.try_flush()?;
            return Ok(true);
        }
        Ok(false)
    }

    pub(crate) fn expire_kitty_probe(&mut self, now: Duration) {
        self.kitty.expire_probe(now);
    }

    pub(crate) fn cancel_kitty_probe(&mut self) {
        self.kitty.cancel_probe();
    }

    pub(crate) fn next_kitty_timeout(&self) -> Option<Duration> {
        self.kitty.next_timeout()
    }
}
