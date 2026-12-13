use crate::Hyperlink;
use std::{iter::Peekable, str::CharIndices};

type Chars<'a> = Peekable<CharIndices<'a>>;

// [spec:dtui:req:ink.text.links]
pub(super) fn osc<'a>(chars: &mut Chars<'a>, input: &'a str) -> Option<(&'a str, bool)> {
    let start = chars.peek().map_or(input.len(), |&(i, _)| i);
    while let Some((i, c)) = chars.next() {
        if c == '\x07' {
            return Some((&input[start..i], false));
        }
        if c == '\u{9c}' {
            return Some((&input[start..i], true));
        }
        if c == '\x1b' {
            if chars.next_if(|&(_, next)| next == '\x1b').is_some() {
                continue;
            }
            if chars.next_if(|&(_, next)| next == '\\').is_some() {
                return Some((&input[start..i], true));
            }
        }
    }
    None
}

pub(super) fn control_string(chars: &mut Chars<'_>) {
    while let Some((_, c)) = chars.next() {
        if c == '\u{9c}' {
            return;
        }
        if c == '\x1b' {
            if chars.next_if(|&(_, next)| next == '\x1b').is_some() {
                continue;
            }
            if chars.next_if(|&(_, next)| next == '\\').is_some() {
                return;
            }
        }
    }
}

// [spec:dtui:req:ink.text.links]
pub(super) fn parse_link(payload: &str, st: bool) -> Option<Option<Hyperlink>> {
    let rest = payload.strip_prefix("8;")?;
    let (params, uri) = rest.split_once(';')?;
    if params.is_empty() && uri.is_empty() {
        Some(None)
    } else {
        Some(Some(Hyperlink {
            uri: uri.to_owned(),
            params: params.to_owned(),
            st,
        }))
    }
}
