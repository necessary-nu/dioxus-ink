use super::{
    Input, Key, KeyCode, KeyKind, KittyModifiers,
    mouse::parse_sgr_mouse,
    parser::{RawEvent, is_complete_control_sequence, is_kitty_query_reply},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DecodedEvent {
    Input(Input),
    KittyQueryReply,
    Discarded,
}

#[derive(Default)]
struct ParsedKeypress {
    name: String,
    ctrl: bool,
    meta: bool,
    shift: bool,
    super_key: bool,
    hyper: bool,
    caps_lock: bool,
    num_lock: bool,
    event_type: Option<KeyKind>,
    shifted_key: Option<char>,
    base_layout_key: Option<char>,
    sequence: String,
    is_kitty_protocol: bool,
    is_printable: bool,
    text: Option<String>,
}

const LEGACY_KEY_NAMES: &[(&str, &str)] = &[
    ("OP", "f1"),
    ("OQ", "f2"),
    ("OR", "f3"),
    ("OS", "f4"),
    ("[P", "f1"),
    ("[Q", "f2"),
    ("[R", "f3"),
    ("[S", "f4"),
    ("[11~", "f1"),
    ("[12~", "f2"),
    ("[13~", "f3"),
    ("[14~", "f4"),
    ("[[A", "f1"),
    ("[[B", "f2"),
    ("[[C", "f3"),
    ("[[D", "f4"),
    ("[[E", "f5"),
    ("[15~", "f5"),
    ("[17~", "f6"),
    ("[18~", "f7"),
    ("[19~", "f8"),
    ("[20~", "f9"),
    ("[21~", "f10"),
    ("[23~", "f11"),
    ("[24~", "f12"),
    ("[A", "up"),
    ("[B", "down"),
    ("[C", "right"),
    ("[D", "left"),
    ("[E", "clear"),
    ("[F", "end"),
    ("[H", "home"),
    ("OA", "up"),
    ("OB", "down"),
    ("OC", "right"),
    ("OD", "left"),
    ("OE", "clear"),
    ("OF", "end"),
    ("OH", "home"),
    ("[1~", "home"),
    ("[2~", "insert"),
    ("[3~", "delete"),
    ("[4~", "end"),
    ("[5~", "pageup"),
    ("[6~", "pagedown"),
    ("[[5~", "pageup"),
    ("[[6~", "pagedown"),
    ("[7~", "home"),
    ("[8~", "end"),
    ("[a", "up"),
    ("[b", "down"),
    ("[c", "right"),
    ("[d", "left"),
    ("[e", "clear"),
    ("[2$", "insert"),
    ("[3$", "delete"),
    ("[5$", "pageup"),
    ("[6$", "pagedown"),
    ("[7$", "home"),
    ("[8$", "end"),
    ("Oa", "up"),
    ("Ob", "down"),
    ("Oc", "right"),
    ("Od", "left"),
    ("Oe", "clear"),
    ("[2^", "insert"),
    ("[3^", "delete"),
    ("[5^", "pageup"),
    ("[6^", "pagedown"),
    ("[7^", "home"),
    ("[8^", "end"),
    ("[Z", "tab"),
];

const NON_ALPHANUMERIC_KEYS: &[&str] = &[
    "f1",
    "f2",
    "f3",
    "f4",
    "f5",
    "f6",
    "f7",
    "f8",
    "f9",
    "f10",
    "f11",
    "f12",
    "up",
    "down",
    "right",
    "left",
    "clear",
    "end",
    "home",
    "insert",
    "delete",
    "pageup",
    "pagedown",
    "tab",
    "backspace",
];

const RXVT_SHIFT_KEYS: &[&str] = &[
    "[a", "[b", "[c", "[d", "[e", "[2$", "[3$", "[5$", "[6$", "[7$", "[8$", "[Z",
];

const RXVT_CTRL_KEYS: &[&str] = &[
    "Oa", "Ob", "Oc", "Od", "Oe", "[2^", "[3^", "[5^", "[6^", "[7^", "[8^",
];

const KITTY_SPECIAL_LETTERS: &[(u8, &str)] = &[
    (b'A', "up"),
    (b'B', "down"),
    (b'C', "right"),
    (b'D', "left"),
    (b'E', "clear"),
    (b'F', "end"),
    (b'H', "home"),
    (b'P', "f1"),
    (b'Q', "f2"),
    (b'S', "f4"),
];

const KITTY_SPECIAL_NUMBERS: &[(u32, &str)] = &[
    (2, "insert"),
    (3, "delete"),
    (5, "pageup"),
    (6, "pagedown"),
    (7, "home"),
    (8, "end"),
    (11, "f1"),
    (12, "f2"),
    (13, "f3"),
    (14, "f4"),
    (15, "f5"),
    (17, "f6"),
    (18, "f7"),
    (19, "f8"),
    (20, "f9"),
    (21, "f10"),
    (23, "f11"),
    (24, "f12"),
    (57427, "clear"),
];

const KITTY_CODEPOINT_NAMES: &[(u32, &str)] = &[
    (9, "tab"),
    (27, "escape"),
    (127, "backspace"),
    (57358, "capslock"),
    (57359, "scrolllock"),
    (57360, "numlock"),
    (57361, "printscreen"),
    (57362, "pause"),
    (57363, "menu"),
    (57376, "f13"),
    (57377, "f14"),
    (57378, "f15"),
    (57379, "f16"),
    (57380, "f17"),
    (57381, "f18"),
    (57382, "f19"),
    (57383, "f20"),
    (57384, "f21"),
    (57385, "f22"),
    (57386, "f23"),
    (57387, "f24"),
    (57388, "f25"),
    (57389, "f26"),
    (57390, "f27"),
    (57391, "f28"),
    (57392, "f29"),
    (57393, "f30"),
    (57394, "f31"),
    (57395, "f32"),
    (57396, "f33"),
    (57397, "f34"),
    (57398, "f35"),
    (57399, "kp0"),
    (57400, "kp1"),
    (57401, "kp2"),
    (57402, "kp3"),
    (57403, "kp4"),
    (57404, "kp5"),
    (57405, "kp6"),
    (57406, "kp7"),
    (57407, "kp8"),
    (57408, "kp9"),
    (57409, "kpdecimal"),
    (57410, "kpdivide"),
    (57411, "kpmultiply"),
    (57412, "kpsubtract"),
    (57413, "kpadd"),
    (57415, "kpequal"),
    (57416, "kpseparator"),
    (57417, "left"),
    (57418, "right"),
    (57419, "up"),
    (57420, "down"),
    (57421, "pageup"),
    (57422, "pagedown"),
    (57423, "home"),
    (57424, "end"),
    (57425, "insert"),
    (57426, "delete"),
    (57428, "mediaplay"),
    (57429, "mediapause"),
    (57430, "mediaplaypause"),
    (57431, "mediareverse"),
    (57432, "mediastop"),
    (57433, "mediafastforward"),
    (57434, "mediarewind"),
    (57435, "mediatracknext"),
    (57436, "mediatrackprevious"),
    (57437, "mediarecord"),
    (57438, "lowervolume"),
    (57439, "raisevolume"),
    (57440, "mutevolume"),
    (57441, "leftshift"),
    (57442, "leftcontrol"),
    (57443, "leftalt"),
    (57444, "leftsuper"),
    (57445, "lefthyper"),
    (57446, "leftmeta"),
    (57447, "rightshift"),
    (57448, "rightcontrol"),
    (57449, "rightalt"),
    (57450, "rightsuper"),
    (57451, "righthyper"),
    (57452, "rightmeta"),
    (57453, "isoLevel3Shift"),
    (57454, "isoLevel5Shift"),
];

fn lookup<K: PartialEq, V: Copy>(table: &[(K, V)], key: &K) -> Option<V> {
    table
        .iter()
        .find_map(|(entry, value)| (entry == key).then_some(*value))
}

fn is_ascii_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn resolve_event_type(value: u32) -> KeyKind {
    match value {
        3 => KeyKind::Release,
        2 => KeyKind::Repeat,
        _ => KeyKind::Press,
    }
}

// [spec:dtui:req:ink.input.kitty-events]
fn apply_kitty_modifiers(key: &mut ParsedKeypress, parameter: Option<u32>) {
    let bits = parameter.map_or(0, |n| n.saturating_sub(1)) as u8;
    let mods = KittyModifiers::from_bits_truncate(bits);
    key.ctrl = mods.contains(KittyModifiers::CTRL);
    key.shift = mods.contains(KittyModifiers::SHIFT);
    key.meta = mods.intersects(KittyModifiers::META | KittyModifiers::ALT);
    key.super_key = mods.contains(KittyModifiers::SUPER);
    key.hyper = mods.contains(KittyModifiers::HYPER);
    key.caps_lock = mods.contains(KittyModifiers::CAPS_LOCK);
    key.num_lock = mods.contains(KittyModifiers::NUM_LOCK);
}

fn parse_kitty_mod_part(part: &str, allow_empty_mod: bool) -> Option<(Option<u32>, u32)> {
    let mut subs = part.split(':');
    let m = subs.next()?;
    let valid_mod = if allow_empty_mod {
        m.bytes().all(|b| b.is_ascii_digit())
    } else {
        is_ascii_digits(m)
    };
    if !valid_mod {
        return None;
    }
    let event_type = match subs.next() {
        None => 1,
        Some(e) => {
            if !is_ascii_digits(e) || subs.next().is_some() {
                return None;
            }
            e.parse::<u32>().unwrap_or(1)
        }
    };
    let parsed_mod = (!m.is_empty()).then(|| m.parse::<u32>().unwrap_or(0));
    Some((parsed_mod, event_type))
}

// [spec:dtui:req:ink.input.kitty-events]
fn parse_kitty_csi_u(s: &str) -> Option<ParsedKeypress> {
    let body = s.strip_prefix("\x1b[")?.strip_suffix('u')?;
    let mut parts = body.split(';');
    let key_part = parts.next()?;
    let mod_part = parts.next();
    let text_part = parts.next();
    if parts.next().is_some() {
        return None;
    }

    let mut key_subs = key_part.split(':');
    let primary_str = key_subs.next()?;
    if !is_ascii_digits(primary_str) {
        return None;
    }
    let mut shifted_key = None;
    let mut base_layout_key = None;
    if let Some(shifted) = key_subs.next() {
        if !shifted.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        if !shifted.is_empty() {
            shifted_key = shifted.parse::<u32>().ok().and_then(char::from_u32);
        }
        if let Some(base) = key_subs.next() {
            if !is_ascii_digits(base) || key_subs.next().is_some() {
                return None;
            }
            base_layout_key = base.parse::<u32>().ok().and_then(char::from_u32);
        }
    }

    let (mod_param, event_type) = match mod_part {
        None => (None, 1),
        Some(part) => parse_kitty_mod_part(part, true)?,
    };

    if let Some(text_field) = text_part
        && (text_field.is_empty() || !text_field.bytes().all(|b| b.is_ascii_digit() || b == b':'))
    {
        return None;
    }

    let mut codepoint = primary_str.parse::<u32>().ok().unwrap_or(u32::MAX);
    if codepoint == 57414 {
        codepoint = 13;
    }
    let Some(ch) = char::from_u32(codepoint) else {
        // Invalid Kitty CSI-u codepoints must stay on the Kitty path so legacy parsing cannot misclassify them.
        return Some(ParsedKeypress {
            sequence: s.to_owned(),
            is_kitty_protocol: true,
            ..Default::default()
        });
    };

    let mut text = text_part.map(|field| {
        field
            .split(':')
            .map(|cp| {
                cp.parse::<u32>()
                    .ok()
                    .and_then(char::from_u32)
                    .unwrap_or('?')
            })
            .collect::<String>()
    });

    let (name, is_printable) = if codepoint == 32 {
        ("space".to_owned(), true)
    } else if codepoint == 13 {
        ("return".to_owned(), true)
    } else if let Some(named) = lookup(KITTY_CODEPOINT_NAMES, &codepoint) {
        (named.to_owned(), false)
    } else if codepoint < 32
        || (127..=159).contains(&codepoint)
        || (57344..=63743).contains(&codepoint)
    {
        (String::new(), false)
    } else {
        (ch.to_lowercase().to_string(), true)
    };

    if is_printable && text.is_none() {
        text = Some(ch.to_string());
    }

    let mut key = ParsedKeypress {
        name,
        event_type: Some(resolve_event_type(event_type)),
        shifted_key,
        base_layout_key,
        sequence: s.to_owned(),
        is_kitty_protocol: true,
        is_printable: is_printable || text.is_some(),
        text,
        ..Default::default()
    };
    apply_kitty_modifiers(&mut key, mod_param);
    Some(key)
}

// [spec:dtui:req:ink.input.kitty-events]
fn parse_kitty_special_key(s: &str) -> Option<ParsedKeypress> {
    let rest = s.strip_prefix("\x1b[")?;
    let term = *rest.as_bytes().last()?;
    if !(term.is_ascii_alphabetic() || term == b'~') {
        return None;
    }
    let body = &rest[..rest.len() - 1];
    let mut parts = body.split(';');
    let num_str = parts.next()?;
    if !is_ascii_digits(num_str) {
        return None;
    }
    let number = num_str.parse::<u32>().ok()?;
    let (mod_param, event_type) = match parts.next() {
        None => (None, 1),
        Some(part) => {
            if parts.next().is_some() {
                return None;
            }
            parse_kitty_mod_part(part, false)?
        }
    };

    if term != b'~' && number != 1 {
        return None;
    }
    let name = if term == b'~' {
        lookup(KITTY_SPECIAL_NUMBERS, &number)?
    } else {
        lookup(KITTY_SPECIAL_LETTERS, &term)?
    };
    let mut key = ParsedKeypress {
        name: name.to_owned(),
        event_type: Some(resolve_event_type(event_type)),
        sequence: s.to_owned(),
        is_kitty_protocol: true,
        is_printable: false,
        ..Default::default()
    };
    apply_kitty_modifiers(&mut key, mod_param);
    Some(key)
}

fn parse_fn_key(s: &str) -> Option<ParsedKeypress> {
    let esc_count = s.bytes().take_while(|&b| b == 0x1b).count();
    if esc_count == 0 {
        return None;
    }
    let rest = &s[esc_count..];
    let (prefix, after) = if let Some(after) = rest.strip_prefix("[[") {
        ("[[", after)
    } else if let Some(after) = rest.strip_prefix('[') {
        ("[", after)
    } else if let Some(after) = rest.strip_prefix('O') {
        ("O", after)
    } else if let Some(after) = rest.strip_prefix('N') {
        ("N", after)
    } else {
        return None;
    };

    let bytes = after.as_bytes();
    let (code, mod_param) = {
        let digit_end = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
        let tilde_match = if digit_end > 0 {
            let num = &after[..digit_end];
            let mut pos = digit_end;
            let mut modifier = None;
            if bytes.get(pos) == Some(&b';') {
                let mod_start = pos + 1;
                let mod_len = bytes[mod_start..]
                    .iter()
                    .take_while(|b| b.is_ascii_digit())
                    .count();
                if mod_len > 0 {
                    modifier = Some(
                        after[mod_start..mod_start + mod_len]
                            .parse::<u32>()
                            .unwrap_or(1),
                    );
                    pos = mod_start + mod_len;
                }
            }
            if let Some(&term @ (b'~' | b'^' | b'$')) = bytes.get(pos) {
                Some((
                    format!("{prefix}{num}{}", term as char),
                    modifier.unwrap_or(1),
                ))
            } else {
                None
            }
        } else {
            None
        };

        if let Some(matched) = tilde_match {
            matched
        } else {
            let tail = after.strip_prefix("1;").unwrap_or(after);
            let tail_bytes = tail.as_bytes();
            let pos = tail_bytes.iter().take_while(|b| b.is_ascii_digit()).count();
            let &letter = tail_bytes.get(pos)?;
            if !letter.is_ascii_alphabetic() {
                return None;
            }
            let mod_param = if pos > 0 {
                tail[..pos].parse::<u32>().unwrap_or(1)
            } else {
                1
            };
            (format!("{prefix}{}", letter as char), mod_param)
        }
    };

    let modifier = mod_param.wrapping_sub(1);
    let code_ref = code.as_str();
    Some(ParsedKeypress {
        name: lookup(LEGACY_KEY_NAMES, &code_ref).unwrap_or("").to_owned(),
        ctrl: (modifier & 4) != 0 || RXVT_CTRL_KEYS.contains(&code_ref),
        meta: esc_count >= 2 || (modifier & 10) != 0,
        shift: (modifier & 1) != 0 || RXVT_SHIFT_KEYS.contains(&code_ref),
        sequence: s.to_owned(),
        ..Default::default()
    })
}

fn is_unicode_other_category(ch: char) -> bool {
    ch.is_control()
        || matches!(
            ch as u32,
            0x00ad
                | 0x0600..=0x0605
                | 0x061c
                | 0x06dd
                | 0x070f
                | 0x0890..=0x0891
                | 0x08e2
                | 0x180e
                | 0x200b..=0x200f
                | 0x202a..=0x202e
                | 0x2060..=0x206f
                | 0xe000..=0xf8ff
                | 0xfeff
                | 0xfff9..=0xfffb
                | 0xe0001
                | 0xe0020..=0xe007f
                | 0xf0000..=0xffffd
                | 0x100000..=0x10fffd
        )
}

fn parse_keypress(s: &str) -> ParsedKeypress {
    if let Some(kitty) = parse_kitty_csi_u(s) {
        return kitty;
    }
    if let Some(kitty_special) = parse_kitty_special_key(s) {
        return kitty_special;
    }

    let mut key = ParsedKeypress {
        sequence: s.to_owned(),
        ..Default::default()
    };

    if matches!(s, "\r" | "\x1b\r") {
        key.name = "return".to_owned();
        key.meta = s.len() == 2;
    } else if matches!(s, "\x1bOM" | "\x1b\x1bOM") {
        key.name = "return".to_owned();
        key.sequence = "\r".to_owned();
        key.meta = s.len() == 4;
    } else if s == "\n" {
        key.name = "enter".to_owned();
    } else if matches!(s, "\t" | "\x1b\t") {
        key.name = "tab".to_owned();
        key.meta = s.len() == 2;
    } else if matches!(s, "\x08" | "\x1b\x08" | "\x7f" | "\x1b\x7f") {
        key.name = "backspace".to_owned();
        key.meta = s.starts_with('\x1b');
    } else if matches!(s, "\x1b" | "\x1b\x1b") {
        key.name = "escape".to_owned();
        key.meta = s.len() == 2;
    } else if matches!(s, " " | "\x1b " | "\x00" | "\x1b\x00") {
        key.name = "space".to_owned();
        key.ctrl = s.ends_with('\x00');
        key.meta = s.len() == 2;
    } else if let Some(ctrl_byte) = s.strip_prefix('\x1b').or(Some(s)).and_then(|tail| {
        (tail.len() == 1 && tail.as_bytes()[0] <= 0x1f).then(|| tail.as_bytes()[0])
    }) {
        let ch = (ctrl_byte + if ctrl_byte <= 26 { 96 } else { 64 }) as char;
        key.name = ch.to_string();
        key.ctrl = true;
        key.meta = s.len() == 2;
    } else if s.len() == 1 && s.as_bytes()[0].is_ascii_digit() {
        key.name = "number".to_owned();
    } else if s.len() == 1 && s.as_bytes()[0].is_ascii_lowercase() {
        key.name = s.to_owned();
    } else if s.len() == 1 && s.as_bytes()[0].is_ascii_uppercase() {
        key.name = s.to_ascii_lowercase();
        key.shift = true;
    } else if let Some(ch) = s.strip_prefix('\x1b').and_then(|tail| {
        let mut chars = tail.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) if c != '[' && !is_unicode_other_category(c) => Some(c),
            _ => None,
        }
    }) {
        key.name = ch.to_lowercase().to_string();
        key.meta = true;
        key.shift = ch.is_ascii_uppercase();
    } else if let Some(fn_key) = parse_fn_key(s) {
        return fn_key;
    }
    key
}

// [spec:dtui:req:ink.input.keys]
fn to_key(keypress: ParsedKeypress) -> Key {
    let mut input = if keypress.is_kitty_protocol {
        if keypress.is_printable {
            keypress.text.unwrap_or_else(|| keypress.name.clone())
        } else {
            String::new()
        }
    } else if keypress.ctrl {
        if keypress.name == "space" {
            " ".to_owned()
        } else {
            keypress.name.clone()
        }
    } else {
        keypress.sequence
    };

    if !keypress.is_kitty_protocol && NON_ALPHANUMERIC_KEYS.contains(&keypress.name.as_str()) {
        input.clear();
    }
    if let Some(stripped) = input.strip_prefix('\x1b') {
        input = stripped.to_owned();
    }

    let shift = keypress.shift
        || (!keypress.is_kitty_protocol
            && input.len() == 1
            && input.as_bytes()[0].is_ascii_uppercase());

    let code = match keypress.name.as_str() {
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "pageup" => KeyCode::PageUp,
        "pagedown" => KeyCode::PageDown,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "return" => KeyCode::Enter,
        "escape" => KeyCode::Escape,
        "tab" => KeyCode::Tab,
        "backspace" => KeyCode::Backspace,
        "delete" => KeyCode::Delete,
        "insert" => KeyCode::Insert,
        "clear" => KeyCode::Clear,
        other => {
            if let Some(n) = other.strip_prefix('f').and_then(|d| d.parse::<u8>().ok()) {
                KeyCode::Function(n)
            } else {
                let mut chars = input.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) => KeyCode::Char(c),
                    (Some(_), Some(_)) => KeyCode::Text(input.clone()),
                    (None, _) => KeyCode::Null,
                }
            }
        }
    };

    Key {
        code,
        kind: keypress.event_type.unwrap_or(KeyKind::Press),
        event_type: keypress.event_type,
        input,
        shifted_key: keypress.shifted_key,
        base_layout_key: keypress.base_layout_key,
        shift,
        ctrl: keypress.ctrl,
        meta: keypress.meta,
        super_key: keypress.super_key,
        hyper: keypress.hyper,
        caps_lock: keypress.caps_lock,
        num_lock: keypress.num_lock,
    }
}

pub(crate) fn decode_key(sequence: &str) -> Key {
    let keypress = parse_keypress(sequence);
    to_key(keypress)
}

#[cfg(test)]
pub(crate) fn decode_event(event: RawEvent) -> DecodedEvent {
    decode_event_with_mouse(event, false)
}

// [spec:dtui:req:ink.input.chunks]
pub(crate) fn decode_event_with_mouse(event: RawEvent, mouse_active: bool) -> DecodedEvent {
    match event {
        RawEvent::Paste(text) => DecodedEvent::Input(Input::Paste(text)),
        RawEvent::Sequence(sequence) => {
            if is_kitty_query_reply(&sequence) {
                return DecodedEvent::KittyQueryReply;
            }
            if mouse_active && let Some(mouse) = parse_sgr_mouse(&sequence) {
                return DecodedEvent::Input(Input::Mouse(mouse));
            }
            let keypress = parse_keypress(&sequence);
            if is_complete_control_sequence(&sequence)
                && !keypress.is_kitty_protocol
                && keypress.name.is_empty()
            {
                return DecodedEvent::Discarded;
            }
            DecodedEvent::Input(Input::Key(to_key(keypress)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_kitty_csi_u_and_special_keys() {
        let repeat = decode_key("\x1b[97;5:2u");
        assert_eq!(repeat.code, KeyCode::Char('a'));
        assert_eq!(repeat.input(), "a");
        assert_eq!(repeat.kind, KeyKind::Repeat);
        assert_eq!(repeat.event_type, Some(KeyKind::Repeat));
        assert!(repeat.ctrl);

        let release = decode_key("\x1b[3;1:3~");
        assert_eq!(release.code, KeyCode::Delete);
        assert_eq!(release.input(), "");
        assert_eq!(release.kind, KeyKind::Release);
        assert_eq!(release.event_type, Some(KeyKind::Release));

        let text = decode_key("\x1b[97;1;97:98u");
        assert_eq!(text.code, KeyCode::Text("ab".into()));
        assert_eq!(text.input(), "ab");
        assert_eq!(text.event_type, Some(KeyKind::Press));

        let keypad_enter = decode_key("\x1b[57414u");
        assert_eq!(keypad_enter.code, KeyCode::Enter);
        assert_eq!(keypad_enter.input(), "\r");
        assert_eq!(keypad_enter.event_type, Some(KeyKind::Press));

        let f13 = decode_key("\x1b[57376u");
        assert_eq!(f13.code, KeyCode::Function(13));
        assert_eq!(f13.input(), "");
        assert_eq!(f13.event_type, Some(KeyKind::Press));

        let invalid = decode_event(RawEvent::Sequence("\x1b[9999999u".into()));
        assert_eq!(
            invalid,
            DecodedEvent::Input(Input::Key(Key::press(KeyCode::Null)))
        );
    }

    #[test]
    fn decodes_legacy_csi_ss3_rxvt_and_meta_keys() {
        let mut legacy_up = Key::press(KeyCode::Up);
        legacy_up.ctrl = true;
        let mut kitty_up = legacy_up.clone();
        kitty_up.event_type = Some(KeyKind::Press);
        assert_eq!(decode_key("\x1b[1;5A"), kitty_up);
        assert_eq!(decode_key("\x1bOa"), legacy_up);

        let mut shift_ins = Key::press(KeyCode::Insert);
        shift_ins.shift = true;
        assert_eq!(decode_key("\x1b[2$"), shift_ins);

        let mut ctrl_del = Key::press(KeyCode::Delete);
        ctrl_del.ctrl = true;
        assert_eq!(decode_key("\x1b[3^"), ctrl_del);

        let mut meta_ret = Key::press(KeyCode::Enter);
        meta_ret.meta = true;
        assert_eq!(decode_key("\x1b\r"), meta_ret);
        assert_eq!(decode_key("\x1b\x1bOM"), meta_ret);

        let mut ctrl_f3 = Key::press(KeyCode::Function(3));
        ctrl_f3.ctrl = true;
        assert_eq!(decode_key("\x1b[1;5R"), ctrl_f3);

        let mut shift_tab = Key::press(KeyCode::Tab);
        shift_tab.shift = true;
        assert_eq!(decode_key("\x1b[Z"), shift_tab);

        assert_eq!(decode_key("\x1b[E"), Key::press(KeyCode::Clear));
        assert_eq!(decode_key("\x1b[[A"), Key::press(KeyCode::Function(1)));
        assert_eq!(decode_key("\x1b[[5~"), Key::press(KeyCode::PageUp));
    }

    #[test]
    fn filters_replies_and_decodes_flushed_partials() {
        for reply in [
            "\x1b[?62;22c",
            "\x1b[>0;276;0c",
            "\x1b[12;34R",
            "\x1b[I",
            "\x1b[O",
            "\x1b[<0;10;20M",
            "\x1b[?2026;1$y",
            "\x1bOZ",
            "\x1b[999~",
        ] {
            assert_eq!(
                decode_event(RawEvent::Sequence(reply.into())),
                DecodedEvent::Discarded,
                "{reply:?}"
            );
        }
        assert_eq!(
            decode_event(RawEvent::Sequence("\x1b[?31u".into())),
            DecodedEvent::KittyQueryReply
        );
        assert_eq!(decode_key("\x1b["), Key::press(KeyCode::Char('[')));
        assert_eq!(
            decode_key("\x1b[1;"),
            Key::press(KeyCode::Text("[1;".into()))
        );
        let mut flushed_o = Key::press(KeyCode::Char('O'));
        flushed_o.meta = true;
        flushed_o.shift = true;
        assert_eq!(decode_key("\x1bO"), flushed_o);
    }

    // [spec:dtui:req:ink.input.kitty-events/test]
    #[test]
    fn decodes_kitty_phases_alternates_text_and_modifiers() -> Result<(), String> {
        struct Report {
            rows: Vec<(
                KeyCode,
                String,
                Option<char>,
                Option<char>,
                Option<KeyKind>,
                u8,
            )>,
            discarded: Vec<DecodedEvent>,
        }

        fn mod_bits(k: &Key) -> u8 {
            u8::from(k.shift)
                | (u8::from(k.meta) << 1)
                | (u8::from(k.ctrl) << 2)
                | (u8::from(k.super_key) << 3)
                | (u8::from(k.hyper) << 4)
                | (u8::from(k.caps_lock) << 5)
                | (u8::from(k.num_lock) << 6)
        }

        fn capture() -> Report {
            let rows = [
                "\x1b[97:65;2;65u",
                "\x1b[1089::99;5:2u",
                "\x1b[1089:1057:99;256:3;1057:769u",
                "\x1b[97;9u",
                "\x1b[1;9R",
                "\x1b[97;65;65u",
                "\x1b[97;1;97:55296:9999999::98u",
            ]
            .into_iter()
            .map(|seq| {
                let k = decode_key(seq);
                let bits = mod_bits(&k);
                (
                    k.code,
                    k.input,
                    k.shifted_key,
                    k.base_layout_key,
                    k.event_type,
                    bits,
                )
            })
            .collect();
            let discarded = ["\x1b[97:65:;2u", "\x1b[97;1;u"]
                .into_iter()
                .map(|seq| decode_event(RawEvent::Sequence(seq.into())))
                .collect();
            Report { rows, discarded }
        }

        fn verify(Report { rows, discarded }: Report) -> Result<(), String> {
            let expected = vec![
                (
                    KeyCode::Char('A'),
                    "A".into(),
                    Some('A'),
                    None,
                    Some(KeyKind::Press),
                    0b000_0001,
                ),
                (
                    KeyCode::Char('с'),
                    "с".into(),
                    None,
                    Some('c'),
                    Some(KeyKind::Repeat),
                    0b000_0100,
                ),
                (
                    KeyCode::Text("С\u{0301}".into()),
                    "С\u{0301}".into(),
                    Some('С'),
                    Some('c'),
                    Some(KeyKind::Release),
                    0b111_1111,
                ),
                (
                    KeyCode::Char('a'),
                    "a".into(),
                    None,
                    None,
                    Some(KeyKind::Press),
                    0b000_1000,
                ),
                (
                    KeyCode::Function(3),
                    String::new(),
                    None,
                    None,
                    None,
                    0b000_0010,
                ),
                (
                    KeyCode::Char('A'),
                    "A".into(),
                    None,
                    None,
                    Some(KeyKind::Press),
                    0b010_0000,
                ),
                (
                    KeyCode::Text("a???b".into()),
                    "a???b".into(),
                    None,
                    None,
                    Some(KeyKind::Press),
                    0,
                ),
            ];
            if rows != expected {
                return Err(format!(
                    "decoded mismatch:\n  got:  {rows:?}\n  want: {expected:?}"
                ));
            }
            if discarded != [DecodedEvent::Discarded, DecodedEvent::Discarded] {
                return Err(format!("expected discarded sequences, got {discarded:?}"));
            }
            Ok(())
        }

        let observed = capture();
        verify(observed)
    }
}
