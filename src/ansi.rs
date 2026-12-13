use crate::{Frame, TextStyle};
use std::fmt::Write;

const BASIC: [&str; 8] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
];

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
    let offset = BASIC.iter().position(|&s| s == basic)?;
    Some((base + offset + if basic == name { 0 } else { 60 }).to_string())
}

impl TextStyle {
    fn apply_sgr(&mut self, parameters: &str, base: &Self) {
        let parameters = parameters.replace("::", ":").replace(':', ";");
        let mut codes = parameters.split(';').map(|s| {
            if s.is_empty() {
                Some(0)
            } else {
                s.parse::<u8>().ok()
            }
        });
        while let Some(Some(code)) = codes.next() {
            match code {
                0 => self.clone_from(base),
                1 => self.bold = true,
                2 => self.dim = true,
                3 => self.italic = true,
                4 => self.underline = true,
                7 => self.inverse = true,
                9 => self.strikethrough = true,
                22 => (self.bold, self.dim) = (base.bold, base.dim),
                23 => self.italic = base.italic,
                24 => self.underline = base.underline,
                27 => self.inverse = base.inverse,
                29 => self.strikethrough = base.strikethrough,
                39 => self.color.clone_from(&base.color),
                49 => self.background.clone_from(&base.background),
                30..=38 | 40..=48 | 90..=97 | 100..=107 => {
                    let target = if matches!(code, 40..=48 | 100..=107) {
                        &mut self.background
                    } else {
                        &mut self.color
                    };
                    let index = usize::from(code % 10);
                    let mut next = || codes.next().flatten();
                    let value = match index {
                        8 => match next() {
                            Some(5) => next().map(|n| format!("ansi256({n})")),
                            Some(2) => match (next(), next(), next()) {
                                (Some(r), Some(g), Some(b)) => Some(format!("rgb({r},{g},{b})")),
                                _ => None,
                            },
                            _ => None,
                        },
                        _ if code >= 90 => Some(format!("{}Bright", BASIC[index])),
                        _ => Some(BASIC[index].into()),
                    };
                    if value.is_some() {
                        *target = value;
                    }
                }
                _ => {}
            }
        }
    }

    fn attributes(&self) -> Vec<(String, u8)> {
        let mut codes = Vec::new();
        for (active, open, close) in [
            (self.inverse, "7", 27),
            (self.strikethrough, "9", 29),
            (self.underline, "4", 24),
            (self.italic, "3", 23),
            (self.bold, "1", 22),
        ] {
            if active {
                codes.push((open.to_owned(), close));
            }
        }
        if let Some(bg) = self.background.as_deref().and_then(|v| color(v, true)) {
            codes.push((bg, 49));
        }
        if let Some(fg) = self.color.as_deref().and_then(|v| color(v, false)) {
            codes.push((fg, 39));
        }
        if self.dim {
            codes.push(("2".into(), 22));
        }
        codes
    }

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

// Only SGR affects cell style. Never forward cursor movement or other escape
// sequences from user text or transform results to the output stream.
pub(crate) fn parse_runs(input: &str, base: &TextStyle, mut emit: impl FnMut(&str, &TextStyle)) {
    let mut chars = input.char_indices().peekable();
    let mut style = base.clone();
    let mut start = 0;
    while let Some((offset, c)) = chars.next() {
        if !c.is_control() || matches!(c, '\t' | '\n') {
            continue;
        }
        if start < offset {
            emit(&input[start..offset], &style);
        }
        let control = match c {
            '\x1b' => chars.next().map(|(_, c)| c),
            '\u{9b}' => Some('['),
            '\u{9d}' => Some(']'),
            _ => None,
        };
        match control {
            Some('[') => {
                let begin = chars.peek().map_or(input.len(), |&(i, _)| i);
                for (i, end) in chars.by_ref() {
                    if ('@'..='~').contains(&end) {
                        if end == 'm' {
                            style.apply_sgr(&input[begin..i], base);
                        }
                        break;
                    }
                }
            }
            Some(']' | 'P' | '^' | '_') => {
                while let Some((_, c)) = chars.next() {
                    if matches!(c, '\x07' | '\u{9c}')
                        || (c == '\x1b' && chars.next_if(|&(_, c)| c == '\\').is_some())
                    {
                        break;
                    }
                }
            }
            _ => {}
        }
        start = chars.peek().map_or(input.len(), |&(i, _)| i);
    }
    if start < input.len() {
        emit(&input[start..], &style);
    }
}

pub(crate) fn styled_string<'a>(runs: impl Iterator<Item = (&'a str, &'a TextStyle)>) -> String {
    let mut out = String::new();
    let plain = TextStyle::default();
    let mut last = &plain;
    let mut active = Vec::new();
    for run in runs.map(Some).chain([None]) {
        let (text, style) = run.unwrap_or(("", &plain));
        if last != style {
            let next = style.attributes();
            let mut closed = Vec::new();
            for code in active.iter().rev() {
                let (_, close) = code;
                let replaces_color =
                    matches!(close, 39 | 49) && next.iter().any(|(_, c)| c == close);
                if !replaces_color && !next.contains(code) && !closed.contains(close) {
                    write!(out, "\x1b[{close}m").unwrap();
                    closed.push(*close);
                }
            }
            for code in &next {
                let (open, close) = code;
                if !active.contains(code) || closed.contains(close) {
                    write!(out, "\x1b[{open}m").unwrap();
                }
            }
            active = next;
            last = style;
        }
        out.push_str(text);
    }
    out
}

impl Frame {
    pub(crate) fn string_rows(&self) -> Vec<String> {
        self.rows
            .iter()
            .map(|row| {
                let line =
                    styled_string(row.iter().map(|cell| (cell.symbol.as_str(), &cell.style)));
                line.trim_end().to_owned()
            })
            .collect()
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sgr_preserves_inherited_and_extended_colors() {
        let base = TextStyle {
            color: Some("yellow".into()),
            ..Default::default()
        };
        let mut spans = Vec::new();
        parse_runs(
            "\x1b[1;38;5;202;48;2;3;4;5mA\u{9b}22;39mB\x1b[mC",
            &base,
            |text, style| spans.push((text.to_owned(), style.clone())),
        );
        assert_eq!(spans.len(), 3);
        assert!(spans[0].1.bold);
        assert_eq!(spans[0].1.color.as_deref(), Some("ansi256(202)"));
        assert_eq!(spans[0].1.background.as_deref(), Some("rgb(3,4,5)"));
        assert!(!spans[1].1.bold);
        assert_eq!(spans[1].1.color, base.color);
        assert_eq!(spans[1].1.background, spans[0].1.background);
        assert_eq!(spans[2].1, base);
    }

    #[test]
    fn controls_cannot_reposition_the_cursor() {
        let mut output = String::new();
        parse_runs(
            "a\x1b[2Jb\x1b]0;title\x07c\x1b[?25l\x1b[999m!",
            &TextStyle::default(),
            |s, _| output.push_str(s),
        );
        assert_eq!(output, "abc!");
    }
}
