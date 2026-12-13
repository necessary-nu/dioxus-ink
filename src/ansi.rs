use crate::{Frame, Hyperlink, TextStyle};
use std::fmt::Write;

const BASIC: [&str; 8] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
];

mod color;
mod escapes;
mod links;
use color::color;
pub(crate) use color::{Depth, color as sgr_color};

impl TextStyle {
    fn apply_sgr(&mut self, parameters: &str, base: &Self) {
        let Some(parameters) = escapes::sgr(parameters) else {
            return;
        };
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

// Only SGR and OSC 8 hyperlinks affect cell style. Never forward cursor
// movement or other escape sequences from user text to the output stream.
// [spec:dtui:req:ink.text.links]
pub(crate) fn parse_runs_with_link(
    input: &str,
    base: &TextStyle,
    active_link: &mut Option<Hyperlink>,
    link_opened: &mut bool,
    mut emit: impl FnMut(&str, &TextStyle, bool),
) {
    let mut chars = input.char_indices().peekable();
    let mut style = base.clone();
    style.link.clone_from(active_link);
    let mut start = 0;
    while let Some((offset, c)) = chars.next() {
        if !c.is_control() || matches!(c, '\t' | '\n') {
            continue;
        }
        if start < offset {
            let opened = std::mem::take(link_opened);
            emit(&input[start..offset], &style, opened);
        }
        let control = match c {
            '\x1b' => escapes::escape(&mut chars),
            '\u{9b}' => Some('['),
            '\u{9d}' => Some(']'),
            '\u{90}' | '\u{98}' | '\u{9e}' | '\u{9f}' => Some('P'),
            _ => None,
        };
        match control {
            Some('[') => {
                let begin = chars.peek().map_or(input.len(), |&(i, _)| i);
                let Some((i, end)) = escapes::csi(&mut chars) else {
                    return;
                };
                if end == 'm' {
                    style.apply_sgr(&input[begin..i], base);
                    if style.link != *active_link {
                        active_link.clone_from(&style.link);
                        *link_opened = false;
                    }
                }
            }
            Some(']') => {
                if let Some((payload, st)) = links::osc(&mut chars, input) {
                    if let Some(next_link) = links::parse_link(payload, st) {
                        *link_opened = next_link.is_some();
                        style.link = next_link;
                        active_link.clone_from(&style.link);
                    }
                }
            }
            Some('P' | '^' | '_' | 'X') => links::control_string(&mut chars),
            _ => {}
        }
        start = chars.peek().map_or(input.len(), |&(i, _)| i);
    }
    if start < input.len() {
        let opened = std::mem::take(link_opened);
        emit(&input[start..], &style, opened);
    }
}

#[cfg(test)]
fn parse_runs(input: &str, base: &TextStyle, mut emit: impl FnMut(&str, &TextStyle)) {
    let mut active_link = base.link.clone();
    let mut link_opened = false;
    parse_runs_with_link(
        input,
        base,
        &mut active_link,
        &mut link_opened,
        |text, style, _| emit(text, style),
    );
}

// [spec:dtui:req:ink.text.links]
pub(crate) fn styled_string<'a>(runs: impl Iterator<Item = (&'a str, &'a TextStyle)>) -> String {
    let mut out = String::new();
    let plain = TextStyle::default();
    let mut last = &plain;
    let mut active = Vec::new();
    for run in runs.map(Some).chain([None]) {
        let (text, style) = run.unwrap_or(("", &plain));
        if last != style {
            let link_changed = last.link != style.link;
            if link_changed && style.link.is_none() {
                if let Some(old_link) = &last.link {
                    out.push_str(old_link.close());
                }
            }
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
            if link_changed {
                if let Some(new_link) = &style.link {
                    out.push_str(&new_link.open());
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
                    .rposition(|c| {
                        c.symbol != " "
                            || (styled && (c.style.background.is_some() || c.style.link.is_some()))
                    })
                    .map_or(0, |i| i + 1);
                let mut line = String::new();
                let default = TextStyle::default();
                let mut style = &default;
                for cell in &row[..end] {
                    if styled && style != &cell.style {
                        let link_changed = style.link != cell.style.link;
                        if link_changed && cell.style.link.is_none() {
                            if let Some(old_link) = &style.link {
                                line.push_str(old_link.close());
                            }
                        }
                        if !style.same_sgr(&cell.style) {
                            if style.has_sgr() {
                                line.push_str("\x1b[0m");
                            }
                            line.push_str(&cell.style.sgr());
                        }
                        if link_changed {
                            if let Some(new_link) = &cell.style.link {
                                line.push_str(&new_link.open());
                            }
                        }
                        style = &cell.style;
                    }
                    line.push_str(&cell.symbol);
                }
                if let Some(active_link) = &style.link {
                    line.push_str(active_link.close());
                }
                if style.has_sgr() {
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

    #[test]
    fn osc8_parses_terminators_params_and_resets() {
        let mut spans = Vec::new();
        parse_runs(
            "\x1b]8;id=1;https://a.test\x07A\u{9d}8;;https://b.test\u{9c}B\x1b[0mC\x1b]8;nosemi\x07D\x1b]8;;https://cut",
            &TextStyle::default(),
            |text, style| spans.push((text.to_owned(), style.clone())),
        );
        assert_eq!(spans.len(), 4);
        assert_eq!(
            spans[0].1.link,
            Some(Hyperlink {
                uri: "https://a.test".into(),
                params: "id=1".into(),
                st: false,
            })
        );
        assert_eq!(
            spans[1].1.link,
            Some(Hyperlink {
                uri: "https://b.test".into(),
                params: String::new(),
                st: true,
            })
        );
        assert_eq!(spans[2].1.link, None);
        assert_eq!(spans[3].0, "D");
        assert_eq!(spans[3].1.link, None);
    }
}
