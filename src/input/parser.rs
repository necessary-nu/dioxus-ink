use std::time::Duration;

const ESCAPE: char = '\x1b';
const ESCAPE_BYTE: u8 = 0x1b;
const PASTE_START: &str = "\x1b[200~";
const PASTE_END: &str = "\x1b[201~";
const PASTE_START_PREFIX: &str = "\x1b[200";

/// Ink waits 20 ms before flushing an isolated or incomplete escape sequence.
pub const PENDING_ESCAPE_DELAY: Duration = Duration::from_millis(20);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RawEvent {
    Sequence(String),
    Paste(String),
}

enum ControlMatch<'a> {
    Complete {
        sequence: &'a str,
        next_index: usize,
    },
    Pending,
    Invalid,
}

fn is_csi_parameter(cp: u32) -> bool {
    (0x30..=0x3f).contains(&cp)
}

fn is_csi_intermediate(cp: u32) -> bool {
    (0x20..=0x2f).contains(&cp)
}

fn is_csi_final(cp: u32) -> bool {
    (0x40..=0x7e).contains(&cp)
}

fn parse_csi_sequence(input: &str, start: usize, prefix_len: usize) -> ControlMatch<'_> {
    let payload_start = start + prefix_len + 1;
    let bytes = input.as_bytes();
    for (offset, ch) in input[payload_start..].char_indices() {
        let index = payload_start + offset;
        let cp = ch as u32;
        // Legacy terminal function keys like ESC[[A and ESC[[5~ repeat '[' at payload start.
        if cp == 0x5b && index == payload_start {
            continue;
        }
        // Shifted rxvt editing keys end in '$', which is normally a CSI intermediate byte.
        let is_rxvt_shift = cp == 0x24
            && index == payload_start + 1
            && matches!(
                bytes[payload_start],
                b'2' | b'3' | b'5' | b'6' | b'7' | b'8'
            );
        if is_rxvt_shift || is_csi_final(cp) {
            let next_index = index + ch.len_utf8();
            return ControlMatch::Complete {
                sequence: &input[start..next_index],
                next_index,
            };
        }
        if is_csi_parameter(cp) || is_csi_intermediate(cp) {
            continue;
        }
        return ControlMatch::Invalid;
    }
    ControlMatch::Pending
}

fn parse_ss3_sequence(input: &str, start: usize, prefix_len: usize) -> ControlMatch<'_> {
    let payload_start = start + prefix_len + 1;
    for (offset, ch) in input[payload_start..].char_indices() {
        let index = payload_start + offset;
        let cp = ch as u32;
        if is_csi_final(cp) {
            let next_index = index + ch.len_utf8();
            return ControlMatch::Complete {
                sequence: &input[start..next_index],
                next_index,
            };
        }
        if cp != 0x3b && !(0x30..=0x39).contains(&cp) {
            return ControlMatch::Invalid;
        }
    }
    ControlMatch::Pending
}

fn parse_control_sequence(input: &str, start: usize, prefix_len: usize) -> ControlMatch<'_> {
    match input.as_bytes().get(start + prefix_len) {
        None => ControlMatch::Pending,
        Some(b'[') => parse_csi_sequence(input, start, prefix_len),
        Some(b'O') => parse_ss3_sequence(input, start, prefix_len),
        Some(_) => ControlMatch::Invalid,
    }
}

pub(crate) fn is_complete_control_sequence(input: &str) -> bool {
    let bytes = input.as_bytes();
    if bytes.first() != Some(&ESCAPE_BYTE) {
        return false;
    }
    let prefix_len = if bytes.get(1) == Some(&ESCAPE_BYTE) {
        2
    } else {
        1
    };
    matches!(
        parse_control_sequence(input, 0, prefix_len),
        ControlMatch::Complete { next_index, .. } if next_index == input.len()
    )
}

pub(crate) fn is_kitty_query_reply(input: &str) -> bool {
    let Some(digits) = input
        .strip_prefix("\x1b[?")
        .and_then(|s| s.strip_suffix('u'))
    else {
        return false;
    };
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

fn parse_escaped_code_point(input: &str, escape_index: usize) -> (&str, usize) {
    let ch = input[escape_index + 1..]
        .chars()
        .next()
        .expect("caller checked escape is not trailing");
    let next_index = escape_index + 1 + ch.len_utf8();
    (&input[escape_index..next_index], next_index)
}

enum EscapeMatch<'a> {
    Complete {
        sequence: &'a str,
        next_index: usize,
    },
    Pending,
}

fn parse_escape_sequence(input: &str, escape_index: usize) -> EscapeMatch<'_> {
    let bytes = input.as_bytes();
    if escape_index + 1 >= bytes.len() {
        return EscapeMatch::Pending;
    }
    if bytes[escape_index + 1] == ESCAPE_BYTE {
        if escape_index + 2 >= bytes.len() {
            return EscapeMatch::Pending;
        }
        return match parse_control_sequence(input, escape_index, 2) {
            ControlMatch::Pending => EscapeMatch::Pending,
            ControlMatch::Complete {
                sequence,
                next_index,
            } => EscapeMatch::Complete {
                sequence,
                next_index,
            },
            ControlMatch::Invalid => EscapeMatch::Complete {
                sequence: &input[escape_index..escape_index + 2],
                next_index: escape_index + 2,
            },
        };
    }
    match parse_control_sequence(input, escape_index, 1) {
        ControlMatch::Pending => EscapeMatch::Pending,
        ControlMatch::Complete {
            sequence,
            next_index,
        } => EscapeMatch::Complete {
            sequence,
            next_index,
        },
        ControlMatch::Invalid => {
            let (sequence, next_index) = parse_escaped_code_point(input, escape_index);
            EscapeMatch::Complete {
                sequence,
                next_index,
            }
        }
    }
}

fn split_control_bytes(text: &str, events: &mut Vec<RawEvent>) {
    let mut segment_start = 0;
    for (index, ch) in text.char_indices() {
        // Only DEL, BS and Ctrl+C split out of ordinary runs; \r and \t stay intact.
        if !matches!(ch, '\x7f' | '\x08' | '\x03') {
            continue;
        }
        if index > segment_start {
            events.push(RawEvent::Sequence(text[segment_start..index].to_owned()));
        }
        let next = index + ch.len_utf8();
        events.push(RawEvent::Sequence(text[index..next].to_owned()));
        segment_start = next;
    }
    if segment_start < text.len() {
        events.push(RawEvent::Sequence(text[segment_start..].to_owned()));
    }
}

fn parse_keypresses(input: &str) -> (Vec<RawEvent>, String) {
    let mut events = Vec::new();
    let mut index = 0;
    while index < input.len() {
        let Some(rel_escape) = input[index..].find(ESCAPE) else {
            split_control_bytes(&input[index..], &mut events);
            return (events, String::new());
        };
        let escape_index = index + rel_escape;
        if escape_index > index {
            split_control_bytes(&input[index..escape_index], &mut events);
        }
        let EscapeMatch::Complete {
            sequence,
            next_index,
        } = parse_escape_sequence(input, escape_index)
        else {
            return (events, input[escape_index..].to_owned());
        };
        if sequence == PASTE_START {
            let Some(rel_end) = input[next_index..].find(PASTE_END) else {
                return (events, input[escape_index..].to_owned());
            };
            let end_index = next_index + rel_end;
            events.push(RawEvent::Paste(input[next_index..end_index].to_owned()));
            index = end_index + PASTE_END.len();
            continue;
        }
        events.push(RawEvent::Sequence(sequence.to_owned()));
        index = next_index;
    }
    (events, String::new())
}

// [spec:dtui:req:ink.input.chunks]
// [spec:dtui:req:ink.input.paste]
#[derive(Default)]
pub(crate) struct InputParser {
    pending: String,
}

impl InputParser {
    pub(crate) fn push(&mut self, chunk: &str) -> Vec<RawEvent> {
        let combined = if self.pending.is_empty() {
            chunk.to_owned()
        } else {
            let mut buffer = std::mem::take(&mut self.pending);
            buffer.push_str(chunk);
            buffer
        };
        let (events, pending) = parse_keypresses(&combined);
        self.pending = pending;
        events
    }

    pub(crate) fn has_pending_escape(&self) -> bool {
        // Avoid flushing while waiting for the trailing '~' of paste-start or for paste-end.
        self.pending.starts_with(ESCAPE)
            && !self.pending.starts_with(PASTE_START)
            && self.pending != PASTE_START_PREFIX
    }

    pub(crate) fn flush_pending_escape(&mut self) -> Option<String> {
        if !self.pending.starts_with(ESCAPE) {
            return None;
        }
        Some(std::mem::take(&mut self.pending))
    }

    pub(crate) fn reset(&mut self) {
        self.pending.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_controls_and_preserves_plain_runs() {
        let mut parser = InputParser::default();
        assert_eq!(
            parser.push("hello\r\tworld"),
            vec![RawEvent::Sequence("hello\r\tworld".into())]
        );
        assert_eq!(
            parser.push("a\x7f\x7f\x08b\x03c"),
            vec![
                RawEvent::Sequence("a".into()),
                RawEvent::Sequence("\x7f".into()),
                RawEvent::Sequence("\x7f".into()),
                RawEvent::Sequence("\x08".into()),
                RawEvent::Sequence("b".into()),
                RawEvent::Sequence("\x03".into()),
                RawEvent::Sequence("c".into()),
            ]
        );
    }

    #[test]
    fn buffers_fragmented_csi_ss3_and_paste_sequences() {
        for seq in [
            "\x1b[1;5A",
            "\x1b[[5~",
            "\x1b[2$",
            "\x1bO1;5P",
            "\x1b\x1b[A",
            "\x1b[?62;22c",
        ] {
            assert!(is_complete_control_sequence(seq), "{seq:?}");
            for cut in 1..seq.len() {
                let mut parser = InputParser::default();
                assert!(parser.push(&seq[..cut]).is_empty());
                assert!(parser.has_pending_escape());
                assert_eq!(
                    parser.push(&seq[cut..]),
                    vec![RawEvent::Sequence(seq.into())]
                );
                assert!(!parser.has_pending_escape());
            }
        }

        let mut parser = InputParser::default();
        assert!(parser.push("\x1b[200").is_empty());
        assert!(!parser.has_pending_escape());
        assert!(parser.push("~hello").is_empty());
        assert!(!parser.has_pending_escape());
        assert_eq!(
            parser.push("\x1b[201~"),
            vec![RawEvent::Paste("hello".into())]
        );
    }

    #[test]
    fn flushes_and_resets_pending_escapes() {
        let mut parser = InputParser::default();
        assert!(parser.push("\x1b[20").is_empty());
        assert!(parser.has_pending_escape());
        assert_eq!(parser.flush_pending_escape().as_deref(), Some("\x1b[20"));
        assert_eq!(parser.flush_pending_escape(), None);

        assert!(parser.push("\x1bO1;").is_empty());
        parser.reset();
        assert!(!parser.has_pending_escape());
        assert_eq!(parser.flush_pending_escape(), None);

        assert!(is_kitty_query_reply("\x1b[?0u"));
        assert!(is_kitty_query_reply("\x1b[?31u"));
        assert!(!is_kitty_query_reply("\x1b[?u"));
        assert!(!is_complete_control_sequence("\x1b[1;"));
        assert!(!is_complete_control_sequence("\x1ba"));
    }
}
