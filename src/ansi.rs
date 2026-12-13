use crate::{Frame, TextStyle};
use std::fmt::Write;

fn color(value: &str, background: bool) -> Option<String> {
    let base = if background { 40 } else { 30 };
    if let Some(hex) = value.strip_prefix('#')
        && hex.len() == 6
    {
        let n = u32::from_str_radix(hex, 16).ok()?;
        return Some(format!(
            "{};2;{};{};{}",
            base + 8,
            n >> 16,
            n >> 8 & 255,
            n & 255
        ));
    }
    if let Some(rgb) = value.strip_prefix("rgb(").and_then(|s| s.strip_suffix(')')) {
        let channels: Vec<u8> = rgb
            .split(',')
            .map(|c| c.trim().parse())
            .collect::<Result<_, _>>()
            .ok()?;
        if let [r, g, b] = channels.as_slice() {
            return Some(format!("{};2;{r};{g};{b}", base + 8));
        }
    }
    if let Some(index) = value
        .strip_prefix("ansi256(")
        .and_then(|s| s.strip_suffix(')'))
        .and_then(|s| s.parse::<u8>().ok())
    {
        return Some(format!("{};5;{index}", base + 8));
    }
    let name = match value {
        "grey" | "gray" => "blackBright",
        _ => value,
    };
    let basic = name.strip_suffix("Bright").unwrap_or(name);
    let offset = [
        "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
    ]
    .iter()
    .position(|&s| s == basic)?;
    Some((base + offset + if basic == name { 0 } else { 60 }).to_string())
}

impl TextStyle {
    fn sgr(&self) -> String {
        let mut codes = Vec::new();
        for (active, code) in [
            (self.bold, "1"),
            (self.dim, "2"),
            (self.italic, "3"),
            (self.underline, "4"),
            (self.inverse, "7"),
            (self.strikethrough, "9"),
        ] {
            if active {
                codes.push(code.to_owned());
            }
        }
        codes.extend(self.color.as_deref().and_then(|v| color(v, false)));
        codes.extend(self.background.as_deref().and_then(|v| color(v, true)));
        if codes.is_empty() {
            String::new()
        } else {
            format!("\x1b[{}m", codes.join(";"))
        }
    }
}

impl Frame {
    pub fn lines(&self, styled: bool) -> Vec<String> {
        self.rows
            .iter()
            .map(|row| {
                let end = row
                    .iter()
                    .rposition(|c| c.symbol != " " || (styled && c.style.background.is_some()))
                    .map_or(0, |i| i + 1);
                let mut line = String::new();
                let default = TextStyle::default();
                let mut style = &default;
                for cell in &row[..end] {
                    if styled && style != &cell.style {
                        if style != &default {
                            line.push_str("\x1b[0m");
                        }
                        style = &cell.style;
                        line.push_str(&style.sgr());
                    }
                    line.push_str(&cell.symbol);
                }
                if style != &default {
                    line.push_str("\x1b[0m");
                }
                line
            })
            .collect()
    }
}

pub(crate) fn move_to(out: &mut String, from: usize, row: usize, col: usize) {
    out.push('\r');
    if row != from {
        let dir = if row < from { 'A' } else { 'B' };
        write!(out, "\x1b[{}{dir}", row.abs_diff(from)).unwrap();
    }
    if col > 0 {
        write!(out, "\x1b[{col}C").unwrap();
    }
}
