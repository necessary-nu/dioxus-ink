use super::BASIC;
use std::{
    env,
    io::{self, IsTerminal},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Depth {
    Plain,
    Basic,
    Indexed,
    TrueColor,
}

impl Depth {
    pub(crate) fn detect(offscreen: Self) -> Self {
        let force = env::var("FORCE_COLOR").ok();
        let enabled = match force.as_deref() {
            Some("false") => return Self::Plain,
            Some("" | "true") => true,
            Some(value) if value.bytes().all(|b| b.is_ascii_digit()) => {
                return match value.parse::<u32>() {
                    Ok(0) => Self::Plain,
                    Ok(1) => Self::Basic,
                    Ok(2) => Self::Indexed,
                    _ => Self::TrueColor,
                };
            }
            _ => false,
        };
        if !enabled && !io::stdout().is_terminal() {
            return offscreen;
        }
        let term = env::var("TERM").unwrap_or_default();
        let program = env::var("TERM_PROGRAM").unwrap_or_default();
        if term == "dumb" {
            return if enabled { Self::Basic } else { Self::Plain };
        }
        if env::var("COLORTERM").as_deref() == Ok("truecolor")
            || matches!(term.as_str(), "xterm-kitty" | "xterm-ghostty" | "wezterm")
            || (program == "iTerm.app"
                && env::var("TERM_PROGRAM_VERSION").is_ok_and(|v| {
                    v.split('.').next().and_then(|n| n.parse::<u32>().ok()) >= Some(3)
                }))
        {
            Self::TrueColor
        } else if term.ends_with("-256color")
            || term.ends_with("-256")
            || matches!(program.as_str(), "Apple_Terminal" | "iTerm.app")
        {
            Self::Indexed
        } else {
            Self::Basic
        }
    }

    // Resolve component colors before parsing embedded SGR, which already
    // describes exact terminal colors independent of the detected depth.
    // [spec:dtui:req:ink.text.depth]
    pub(crate) fn resolve(self, value: &str) -> Option<String> {
        if self == Self::Plain {
            return None;
        }
        let index = match Color::parse(value)? {
            Color::Named(_) => return Some(value.to_owned()),
            Color::Indexed(index) => index,
            Color::Rgb(_) if self == Self::TrueColor => return Some(value.to_owned()),
            Color::Rgb(rgb) => palette_index(rgb),
        };
        if self == Self::Basic {
            let code = basic_index(index);
            let name = BASIC[usize::from(code % 8)];
            Some(if code < 8 {
                name.into()
            } else {
                format!("{name}Bright")
            })
        } else {
            Some(format!("ansi256({index})"))
        }
    }
}

fn palette_index([r, g, b]: [u8; 3]) -> u8 {
    if r == g && g == b {
        return match r {
            0..=7 => 16,
            249..=255 => 231,
            _ => 232 + ((f64::from(r - 8) / 247.) * 24.).round() as u8,
        };
    }
    let level = |n: u8| (f64::from(n) / 51.).round() as u8;
    16 + 36 * level(r) + 6 * level(g) + level(b)
}

fn basic_index(index: u8) -> u8 {
    match index {
        0..=15 => index,
        232.. => {
            if index >= 244 {
                7
            } else {
                0
            }
        }
        _ => {
            let n = index - 16;
            let (r, g, b) = (n / 36, n / 6 % 6, n % 6);
            u8::from(r >= 3)
                | u8::from(g >= 3) << 1
                | u8::from(b >= 3) << 2
                | u8::from(r.max(g).max(b) == 5) << 3
        }
    }
}

enum Color {
    Named(u8),
    Indexed(u8),
    Rgb([u8; 3]),
}

impl Color {
    fn parse(value: &str) -> Option<Self> {
        if let Some(hex) = value.strip_prefix('#') {
            let run = hex
                .split(|c: char| !c.is_ascii_hexdigit())
                .find(|s| s.len() >= 3)
                .unwrap_or("000");
            let width = if run.len() >= 6 { 2 } else { 1 };
            return Some(Self::Rgb(std::array::from_fn(|i| {
                let digits = &run[i * width..(i + 1) * width];
                u8::from_str_radix(digits, 16).unwrap() * if width == 1 { 17 } else { 1 }
            })));
        }
        let number = |s: &str| {
            let s = s.trim();
            if !s.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            s.parse::<u8>().ok()
        };
        if let Some(rgb) = value.strip_prefix("rgb(").and_then(|s| s.strip_suffix(')')) {
            let mut parts = rgb.split(',');
            let rgb = [
                number(parts.next()?)?,
                number(parts.next()?)?,
                number(parts.next()?)?,
            ];
            return parts.next().is_none().then_some(Self::Rgb(rgb));
        }
        if let Some(index) = value
            .strip_prefix("ansi256(")
            .and_then(|s| s.strip_suffix(')'))
        {
            let index = index.strip_prefix(char::is_whitespace).unwrap_or(index);
            let index = index.strip_suffix(char::is_whitespace).unwrap_or(index);
            if index != index.trim() {
                return None;
            }
            return number(index).map(Self::Indexed);
        }
        let name = match value {
            "grey" | "gray" => "blackBright",
            _ => value,
        };
        let basic = name.strip_suffix("Bright").unwrap_or(name);
        let offset = BASIC.iter().position(|&s| s == basic)? as u8;
        Some(Self::Named(offset + if basic == name { 0 } else { 60 }))
    }
}

pub(super) fn color(value: &str, background: bool) -> Option<String> {
    let base = if background { 40 } else { 30 };
    Some(match Color::parse(value)? {
        Color::Named(code) => (base + code).to_string(),
        Color::Indexed(index) => format!("{};5;{index}", base + 8),
        Color::Rgb([r, g, b]) => format!("{};2;{r};{g};{b}", base + 8),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // [spec:dtui:req:ink.text.depth/test]
    #[test]
    fn component_colors_follow_the_selected_palette() -> Result<(), String> {
        struct Codes {
            source: &'static str,
            expected: [&'static str; 4],
            actual: [String; 4],
        }
        fn convert(source: &'static str, expected: [&'static str; 4]) -> Codes {
            let actual =
                [Depth::Plain, Depth::Basic, Depth::Indexed, Depth::TrueColor].map(|depth| {
                    depth
                        .resolve(source)
                        .and_then(|v| color(&v, true))
                        .unwrap_or_default()
                });
            Codes {
                source,
                expected,
                actual,
            }
        }
        fn check(
            Codes {
                source,
                expected,
                actual,
            }: Codes,
        ) -> Result<(), String> {
            if actual != expected {
                return Err(format!("{source} gave {actual:?}, expected {expected:?}"));
            }
            Ok(())
        }
        check(convert("#f60", ["", "101", "48;5;208", "48;2;255;102;0"]))?;
        check(convert(
            "rgb( 128,128 , 128 )",
            ["", "47", "48;5;244", "48;2;128;128;128"],
        ))?;
        check(convert(
            "ansi256( 222 )",
            ["", "103", "48;5;222", "48;5;222"],
        ))?;
        for invalid in ["", "unknown", "rgb(0,0)", "ansi256(  3)"] {
            check(convert(invalid, [""; 4]))?;
        }
        Ok(())
    }

    // [spec:dtui:req:ink.text.palette/test]
    #[test]
    fn named_colors_select_both_ansi_channels() -> Result<(), String> {
        struct Swatch {
            name: String,
            foreground: u8,
            channels: [Option<String>; 2],
        }

        fn sample(name: String, foreground: u8) -> Swatch {
            let channels = [false, true].map(|background| color(&name, background));
            Swatch {
                name,
                channels,
                foreground,
            }
        }

        fn verify(
            Swatch {
                name,
                channels,
                foreground,
            }: Swatch,
        ) -> Result<(), String> {
            let expected = [foreground, foreground + 10].map(|code| Some(code.to_string()));
            if channels != expected {
                return Err(format!("{name} gave {channels:?}, expected {expected:?}"));
            }
            Ok(())
        }

        for (index, name) in [
            "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
        ]
        .into_iter()
        .enumerate()
        {
            verify(sample(name.to_owned(), 30 + index as u8))?;
            verify(sample(format!("{name}Bright"), 90 + index as u8))?;
        }
        verify(sample("gray".into(), 90))?;
        verify(sample("grey".into(), 90))
    }
}
