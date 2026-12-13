use bitflags::bitflags;
use std::time::Duration;

// [spec:dtui:req:ink.input.kitty-mode]
pub const KITTY_QUERY_TIMEOUT: Duration = Duration::from_millis(200);

// [spec:dtui:req:ink.input.kitty-mode]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum KittyKeyboardMode {
    #[default]
    Auto,
    Enabled,
    Disabled,
}

// [spec:dtui:req:ink.input.kitty-mode]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KittyKeyboardOptions {
    pub mode: KittyKeyboardMode,
    pub flags: KittyFlags,
}

impl Default for KittyKeyboardOptions {
    fn default() -> Self {
        Self {
            mode: KittyKeyboardMode::Auto,
            flags: KittyFlags::default(),
        }
    }
}

impl KittyKeyboardOptions {
    pub fn enabled() -> Self {
        Self {
            mode: KittyKeyboardMode::Enabled,
            ..Self::default()
        }
    }

    pub fn disabled() -> Self {
        Self {
            mode: KittyKeyboardMode::Disabled,
            ..Self::default()
        }
    }

    pub fn with_mode(mut self, mode: KittyKeyboardMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn with_flags(mut self, flags: KittyFlags) -> Self {
        self.flags = flags;
        self
    }
}

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct KittyFlags: u8 {
        const DISAMBIGUATE_ESCAPE_CODES = 1;
        const REPORT_EVENT_TYPES = 2;
        const REPORT_ALTERNATE_KEYS = 4;
        const REPORT_ALL_KEYS_AS_ESCAPE_CODES = 8;
        const REPORT_ASSOCIATED_TEXT = 16;
    }

    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
    pub struct KittyModifiers: u8 {
        const SHIFT = 1;
        const ALT = 2;
        const CTRL = 4;
        const SUPER = 8;
        const HYPER = 16;
        const META = 32;
        const CAPS_LOCK = 64;
        const NUM_LOCK = 128;
    }
}

impl Default for KittyFlags {
    fn default() -> Self {
        Self::DISAMBIGUATE_ESCAPE_CODES
    }
}

impl KittyFlags {
    /// Associated text is defined only for keyboards reporting all keys as escape codes.
    // [spec:dtui:req:ink.input.kitty-flags]
    pub fn wire_bits(mut self) -> u8 {
        if self.contains(Self::REPORT_ASSOCIATED_TEXT) {
            self.insert(Self::REPORT_ALL_KEYS_AS_ESCAPE_CODES);
        }
        self.bits()
    }
}

impl KittyModifiers {
    /// CSI u encodes one plus the mask, so all eight modifiers require a parameter of 256.
    // [spec:dtui:req:ink.input.kitty-flags]
    pub fn from_parameter(parameter: u16) -> Option<Self> {
        let mask = u8::try_from(parameter.checked_sub(1)?).ok()?;
        Self::from_bits(mask)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::{Options, Output};

    // [spec:dtui:req:ink.input.kitty-flags/test]
    #[test]
    fn flags_resolve_and_modifiers_remove_wire_offset() -> Result<(), String> {
        struct Wire {
            flags: u8,
            modifiers: Option<KittyModifiers>,
        }

        fn encode(flags: KittyFlags, parameter: u16) -> Wire {
            Wire {
                flags: flags.wire_bits(),
                modifiers: KittyModifiers::from_parameter(parameter),
            }
        }

        fn check(Wire { flags, modifiers }: Wire) -> Result<(), String> {
            if flags != 26 || modifiers != Some(KittyModifiers::ALT | KittyModifiers::META) {
                return Err(format!("flag mask {flags}, modifiers {modifiers:?}"));
            }
            Ok(())
        }

        let request = KittyFlags::REPORT_ASSOCIATED_TEXT | KittyFlags::REPORT_EVENT_TYPES;
        check(encode(request, 35))
    }

    #[test]
    fn modifiers_accept_the_full_wire_range() {
        for mask in 0..=u8::MAX {
            let modifiers = KittyModifiers::from_parameter(u16::from(mask) + 1).unwrap();
            assert_eq!(modifiers.bits(), mask);
        }
        assert_eq!(KittyModifiers::from_parameter(0), None);
        assert_eq!(KittyModifiers::from_parameter(257), None);
    }

    #[test]
    fn keyboard_selection_survives_suspension() {
        for (request, expected) in [
            (KittyFlags::default(), 1),
            (KittyFlags::empty(), 0),
            (KittyFlags::REPORT_ASSOCIATED_TEXT, 24),
            (KittyFlags::all(), 31),
        ] {
            let options = Options {
                interactive: true,
                ..Default::default()
            }
            .with_kitty_keyboard(KittyKeyboardOptions::enabled().with_flags(request));
            let mut bytes = Vec::new();
            {
                let mut output = Output::new(&mut bytes, options).unwrap();
                output.suspend().unwrap();
                output.resume().unwrap();
            }
            let trace = String::from_utf8(bytes).unwrap();
            assert_eq!(trace.matches(&format!("\x1b[>{expected}u")).count(), 2);
            assert_eq!(trace.matches("\x1b[<u").count(), 2);
        }
    }
}
