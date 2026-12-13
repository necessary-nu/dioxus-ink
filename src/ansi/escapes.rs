use std::{borrow::Cow, iter::Peekable, str::CharIndices};

type Chars<'a> = Peekable<CharIndices<'a>>;

// [spec:dtui:req:ink.text.escapes]
pub(super) fn sgr(parameters: &str) -> Option<Cow<'_, str>> {
    if !parameters
        .bytes()
        .all(|b| matches!(b, b'0'..=b'9' | b';' | b':'))
    {
        return None;
    }
    if !parameters.contains(':') {
        return Some(Cow::Borrowed(parameters));
    }

    // Subparameters belong to a single attribute. Dropping every attribute
    // must not turn an unsupported style into an empty SGR (reset).
    let mut codes = Vec::new();
    for parameter in parameters.split(';') {
        let fields: Vec<_> = parameter.split(':').collect();
        match fields.as_slice() {
            [code] => codes.push(*code),
            ["4", "" | "0", ..] => codes.push("24"),
            ["4", ..] => codes.push("4"),
            ["38" | "48", "5", _] | ["38" | "48", "2", _, _, _] => codes.extend(fields),
            ["38" | "48", "2", "" | "0", _, _, _] => {
                codes.extend_from_slice(&fields[..2]);
                codes.extend_from_slice(&fields[3..]);
            }
            _ => {}
        }
    }
    (!codes.is_empty()).then(|| Cow::Owned(codes.join(";")))
}

fn skip_intermediates(chars: &mut Chars<'_>) -> bool {
    let mut skipped = false;
    while chars.next_if(|&(_, c)| (' '..='/').contains(&c)).is_some() {
        skipped = true;
    }
    skipped
}

pub(super) fn escape(chars: &mut Chars<'_>) -> Option<char> {
    let extended = skip_intermediates(chars);
    let end = chars.next_if(|&(_, c)| ('0'..='~').contains(&c));
    if !extended {
        return end.map(|(_, c)| c);
    }
    if end.is_none() {
        // Ink discards the rest of a malformed escape, including its payload.
        chars.by_ref().last();
    }
    None
}

pub(super) fn csi(chars: &mut Chars<'_>) -> Option<(usize, char)> {
    while chars.next_if(|&(_, c)| ('0'..='?').contains(&c)).is_some() {}
    skip_intermediates(chars);
    chars.next_if(|&(_, c)| ('@'..='~').contains(&c))
}
