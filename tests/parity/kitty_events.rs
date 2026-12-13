use super::input_keys::{ChunkQueue, format_key_event};
use dioxus_tui::prelude::*;
use std::{
    cell::RefCell,
    io::{self, Write},
    rc::Rc,
};

#[derive(Clone, Default)]
struct SharedWriter(Rc<RefCell<Vec<u8>>>);

impl Write for SharedWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn extract_controls(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut found = Vec::new();
    let mut rest = text.as_ref();
    while let Some(pos) = rest.find("\x1b[") {
        let tail = &rest[pos + 2..];
        let mut chars = tail.char_indices();
        if let Some((_, dir @ ('>' | '<'))) = chars.next() {
            let digits_start = dir.len_utf8();
            let mut end = digits_start;
            let mut matched = false;
            for (idx, ch) in tail[digits_start..].char_indices() {
                if ch.is_ascii_digit() {
                    end = digits_start + idx + 1;
                } else {
                    matched = ch == 'u';
                    if matched {
                        end = digits_start + idx + 1;
                    }
                    break;
                }
            }
            if matched {
                found.push(format!("\x1b[{}", &tail[..end]));
                rest = &tail[end..];
                continue;
            }
        }
        rest = tail;
    }
    if found.is_empty() {
        "none".to_owned()
    } else {
        found.join(",")
    }
}

#[derive(Clone, Default)]
struct Trace {
    events: Rc<RefCell<Vec<String>>>,
    #[cfg(test)]
    keys: Rc<RefCell<Vec<Key>>>,
}

impl Trace {
    fn push(&self, input: &str, key: Key) {
        self.events.borrow_mut().push(format_key_event(input, &key));
        #[cfg(test)]
        self.keys.borrow_mut().push(key);
        #[cfg(not(test))]
        let _ = key;
    }
}

fn listener() -> Element {
    let trace = use_context::<Trace>();
    use_input_with_text(true, move |input, key| {
        assert_eq!(input, key.input());
        trace.push(input, key);
    });
    rsx! {}
}

#[derive(Clone, Default)]
struct FocusTrace {
    entries: Rc<RefCell<Vec<String>>>,
    current: Rc<RefCell<String>>,
}

fn focus_probe() -> Element {
    let trace = use_context::<FocusTrace>();
    let manager = use_focus_manager();
    *trace.current.borrow_mut() = manager.focused_id().unwrap_or_else(|| "-".to_owned());
    let _ = use_focus(FocusOptions::default().id("a").auto_focus(true));
    let _ = use_focus(FocusOptions::default().id("b"));
    let entries = trace.entries.clone();
    use_input_with_text(true, move |input, key| {
        entries.borrow_mut().push(format_key_event(input, &key));
    });
    rsx! {}
}

struct SessionResult {
    line: String,
    #[cfg(test)]
    keys: Vec<Key>,
}

fn run_session(
    kitty_flags: Option<KittyFlags>,
    sequences: &[&str],
    exit_on_ctrl_c: bool,
) -> io::Result<SessionResult> {
    let queue = ChunkQueue::default();
    let writer = SharedWriter::default();
    let trace = Trace::default();
    let dom = VirtualDom::new(listener);
    dom.provide_root_context(trace.clone());
    let options = Options {
        columns: 20,
        rows: 24,
        interactive: true,
        stdout_is_tty: true,
        exit_on_ctrl_c,
        kitty_keyboard: kitty_flags.is_some(),
        kitty_mode: KittyKeyboardMode::Enabled,
        kitty_flags: kitty_flags.unwrap_or_default(),
        ..Default::default()
    };
    let mut renderer = Renderer::mount_with_streams(
        dom,
        writer.clone(),
        InputStream::tty(queue.clone()),
        io::sink(),
        options,
    )?;
    for seq in sequences {
        queue.push(seq);
        if !renderer.read_input()? {
            break;
        }
        renderer.render()?;
    }
    renderer.unmount()?;
    let controls = extract_controls(&writer.0.borrow());
    let line = format!("{controls}=>{}", trace.events.borrow().join("|"));
    Ok(SessionResult {
        line,
        #[cfg(test)]
        keys: trace.keys.take(),
    })
}

fn run_focus_session(sequences: &[&str]) -> io::Result<String> {
    let queue = ChunkQueue::default();
    let writer = SharedWriter::default();
    let trace = FocusTrace::default();
    let dom = VirtualDom::new(focus_probe);
    dom.provide_root_context(trace.clone());
    let options = Options {
        columns: 20,
        rows: 24,
        interactive: true,
        stdout_is_tty: true,
        exit_on_ctrl_c: false,
        kitty_keyboard: true,
        kitty_mode: KittyKeyboardMode::Enabled,
        kitty_flags: KittyFlags::DISAMBIGUATE_ESCAPE_CODES | KittyFlags::REPORT_EVENT_TYPES,
        ..Default::default()
    };
    let mut renderer = Renderer::mount_with_streams(
        dom,
        writer.clone(),
        InputStream::tty(queue.clone()),
        io::sink(),
        options,
    )?;
    let initial = trace.current.borrow().clone();
    trace.entries.borrow_mut().push(format!("focus:{initial}"));
    for seq in sequences {
        queue.push(seq);
        renderer.read_input()?;
        renderer.render()?;
        let current = trace.current.borrow().clone();
        trace.entries.borrow_mut().push(format!("focus:{current}"));
    }
    renderer.unmount()?;
    let controls = extract_controls(&writer.0.borrow());
    Ok(format!("{controls}=>{}", trace.entries.borrow().join("|")))
}

const PHASE_SEQUENCES: &[&str] = &[
    "a",
    "\x1b[A",
    "\x1b[Z",
    "\x1b[1;5R",
    "\x1b[97u",
    "\x1b[97;5u",
    "\x1b[1;5A",
    "\x1b[3~",
    "\x1b[97;1:1u",
    "\x1b[97;1:2u",
    "\x1b[97;1:3u",
    "\x1b[97;:2u",
    "\x1b[97;:3u",
    "\x1b[97;1:0u",
    "\x1b[97;1:4u",
    "\x1b[27;1:1u",
    "\x1b[27;1:2u",
    "\x1b[27;1:3u",
    "\x1b[127;1:2u",
    "\x1b[127;1:3u",
    "\x1b[57414;1:2u",
    "\x1b[57414;1:3u",
    "\x1b[1;5:1A",
    "\x1b[1;5:2A",
    "\x1b[1;5:3A",
    "\x1b[3;1:1~",
    "\x1b[3;1:2~",
    "\x1b[3;1:3~",
    "\x1b[57427;1:2~",
    "\x1b[57427;1:3~",
];

const MODIFIER_SEQUENCES: &[&str] = &[
    "a",
    "\x1b[A",
    "\x1b[Z",
    "\x1ba",
    "\x1bA",
    "\x1b1",
    "\x1bÉ",
    "\x1b ",
    "\x1b\r",
    "\x1b\t",
    "\x1b\x7f",
    "\x1b\x08",
    "\x1b\x01",
    "\x1b\x00",
    "\x1b\x1b[A",
    "\x1b[1;3R",
    "\x1b[1;9R",
    "\x1b[97;2u",
    "\x1b[97;3u",
    "\x1b[97;5u",
    "\x1b[97;9u",
    "\x1b[97;17u",
    "\x1b[97;33u",
    "\x1b[97;35u",
    "\x1b[97;65u",
    "\x1b[97;65;65u",
    "\x1b[97;129u",
    "\x1b[57399;129;48u",
    "\x1b[97;25u",
    "\x1b[97;193u",
    "\x1b[97;61u",
    "\x1b[97;256:1u",
    "\x1b[97;256:2u",
    "\x1b[97;256:3u",
    "\x1b[1;9A",
    "\x1b[1;17B",
    "\x1b[1;33C",
    "\x1b[1;65D",
    "\x1b[1;129F",
    "\x1b[1;256:2H",
    "\x1b[3;9:3~",
    "\x1b[3;256:3~",
];

const FOCUS_SEQUENCES: &[&str] = &[
    "\x1b[9;65u",
    "\x1b[9;129u",
    "\x1b[9;9u",
    "\x1b[9;17u",
    "\x1b[9;33u",
    "\x1b[9;1:3u",
    "\x1b[27;9u",
    "\x1b[27;1:3u",
    "\x1b[27;65u",
];

const ALTERNATE_SEQUENCES: &[&str] = &[
    "\x1b[97;2u",
    "\x1b[49;2u",
    "\x1b[1089;5u",
    "\x1b[97:65;2u",
    "\x1b[49:33;2u",
    "\x1b[97:65;2;65u",
    "\x1b[49:33;2;33u",
    "\x1b[1089::99;5u",
    "\x1b[1089::99;1:2u",
    "\x1b[1089:1057:99;6u",
    "\x1b[1089:1057:99;2:3;1057u",
    "\x1b[97:65:97;2:2u",
    "\x1b[97:;2u",
    "\x1b[97:9999999:97;2u",
    "\x1b[9999999:65:97;2u",
    "\x1b[97:65:;2u",
    "\x1b[97:65:97:1;2u",
    "\x1b[57414:13;2u",
];

const ASSOCIATED_TEXT_SEQUENCES: &[&str] = &[
    "\x1b[97;1u",
    "\x1b[97;2u",
    "\x1b[9;1u",
    "\x1b[13;1u",
    "\x1b[57399;129u",
    "\x1b[57376;1u",
    "\x1b[97;2;65u",
    "\x1b[97;65;65u",
    "\x1b[9;1;9u",
    "\x1b[13;1;10u",
    "\x1b[57399;129;48u",
    "\x1b[97;1;97:98:99u",
    "\x1b[101;1;101:769u",
    "\x1b[97;1;128512:30028u",
    "\x1b[97;;72:105u",
    "\x1b[57376;1;120:121u",
    "\x1b[97;1:2;65:66u",
    "\x1b[97;1:3;97:98u",
    "\x1b[97;1;97:55296:9999999::98u",
    "\x1b[97;1;27:97u",
    "\x1b[97;1;u",
];

fn replay() -> io::Result<String> {
    let sections = vec![
        run_session(None, PHASE_SEQUENCES, false)?.line,
        run_session(
            Some(KittyFlags::DISAMBIGUATE_ESCAPE_CODES),
            PHASE_SEQUENCES,
            false,
        )?
        .line,
        run_session(Some(KittyFlags::REPORT_EVENT_TYPES), PHASE_SEQUENCES, false)?.line,
        run_session(
            Some(KittyFlags::DISAMBIGUATE_ESCAPE_CODES | KittyFlags::REPORT_EVENT_TYPES),
            PHASE_SEQUENCES,
            false,
        )?
        .line,
        run_session(
            Some(KittyFlags::DISAMBIGUATE_ESCAPE_CODES | KittyFlags::REPORT_EVENT_TYPES),
            &["\x1b[99;5:3u", "\x1b[99;5:2u", "x"],
            true,
        )?
        .line,
        run_session(
            Some(KittyFlags::DISAMBIGUATE_ESCAPE_CODES | KittyFlags::REPORT_ALTERNATE_KEYS),
            &["\x1b[67;5u", "x"],
            true,
        )?
        .line,
        run_session(
            Some(KittyFlags::DISAMBIGUATE_ESCAPE_CODES | KittyFlags::REPORT_ALTERNATE_KEYS),
            &["\x1b[99:67;5u", "x"],
            true,
        )?
        .line,
        run_session(None, MODIFIER_SEQUENCES, false)?.line,
        run_session(
            Some(
                KittyFlags::DISAMBIGUATE_ESCAPE_CODES
                    | KittyFlags::REPORT_EVENT_TYPES
                    | KittyFlags::REPORT_ASSOCIATED_TEXT,
            ),
            MODIFIER_SEQUENCES,
            false,
        )?
        .line,
        run_focus_session(FOCUS_SEQUENCES)?,
        run_session(None, ALTERNATE_SEQUENCES, false)?.line,
        run_session(
            Some(KittyFlags::DISAMBIGUATE_ESCAPE_CODES),
            ALTERNATE_SEQUENCES,
            false,
        )?
        .line,
        run_session(
            Some(KittyFlags::REPORT_ALTERNATE_KEYS),
            ALTERNATE_SEQUENCES,
            false,
        )?
        .line,
        run_session(
            Some(
                KittyFlags::REPORT_ALTERNATE_KEYS
                    | KittyFlags::REPORT_EVENT_TYPES
                    | KittyFlags::REPORT_ASSOCIATED_TEXT,
            ),
            ALTERNATE_SEQUENCES,
            false,
        )?
        .line,
        run_session(None, ASSOCIATED_TEXT_SEQUENCES, false)?.line,
        run_session(
            Some(KittyFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES),
            ASSOCIATED_TEXT_SEQUENCES,
            false,
        )?
        .line,
        run_session(
            Some(KittyFlags::REPORT_ASSOCIATED_TEXT),
            ASSOCIATED_TEXT_SEQUENCES,
            false,
        )?
        .line,
        run_session(
            Some(
                KittyFlags::DISAMBIGUATE_ESCAPE_CODES
                    | KittyFlags::REPORT_EVENT_TYPES
                    | KittyFlags::REPORT_ALTERNATE_KEYS
                    | KittyFlags::REPORT_ASSOCIATED_TEXT,
            ),
            ASSOCIATED_TEXT_SEQUENCES,
            false,
        )?
        .line,
    ];
    Ok(format!("{}\n", sections.join("\n")))
}

pub(super) fn run() -> io::Result<()> {
    io::stdout().write_all(replay()?.as_bytes())
}

// [spec:dtui:req:ink.input.kitty-events/test]
#[test]
fn kitty_events_preserve_phases_alternates_text_and_modifiers() -> Result<(), String> {
    struct KittyAudit {
        alternates: String,
        controls: String,
        ctrl_c: [String; 3],
    }

    fn format_alt(key: &Key) -> String {
        let opt = |ch: Option<char>| ch.map_or_else(|| "-".to_owned(), |c| c.to_string());
        format!(
            "{}|{}|{}|{:?}",
            key.input,
            opt(key.shifted_key),
            opt(key.base_layout_key),
            key.event_type
        )
    }

    fn collect(flags: Option<KittyFlags>) -> KittyAudit {
        let alternate_run = run_session(flags, ALTERNATE_SEQUENCES, false).unwrap();
        let alternates = alternate_run
            .keys
            .iter()
            .map(format_alt)
            .collect::<Vec<_>>()
            .join(";");
        let output = replay().unwrap();
        let lines: Vec<&str> = output.lines().collect();
        let controls = lines
            .iter()
            .map(|line| line.split_once("=>").unwrap().0)
            .collect::<Vec<_>>()
            .join(";");
        KittyAudit {
            alternates,
            controls,
            ctrl_c: [
                lines[4].to_owned(),
                lines[5].to_owned(),
                lines[6].to_owned(),
            ],
        }
    }

    fn check(
        KittyAudit {
            alternates,
            controls,
            ctrl_c,
        }: KittyAudit,
    ) -> Result<(), String> {
        let expected_alternates = concat!(
            "a|-|-|Some(Press);1|-|-|Some(Press);с|-|-|Some(Press);",
            "a|A|-|Some(Press);1|!|-|Some(Press);A|A|-|Some(Press);!|!|-|Some(Press);",
            "с|-|c|Some(Press);с|-|c|Some(Repeat);с|С|c|Some(Press);С|С|c|Some(Release);",
            "a|A|a|Some(Repeat);a|-|-|Some(Press);a|-|a|Some(Press);",
            "|-|-|None;\r|\r|-|Some(Press)",
        );
        let expected_controls = concat!(
            "none;\x1b[>1u,\x1b[<u;\x1b[>2u,\x1b[<u;\x1b[>3u,\x1b[<u;",
            "\x1b[>3u,\x1b[<u;\x1b[>5u,\x1b[<u;\x1b[>5u,\x1b[<u;",
            "none;\x1b[>27u,\x1b[<u;\x1b[>3u,\x1b[<u;",
            "none;\x1b[>1u,\x1b[<u;\x1b[>4u,\x1b[<u;\x1b[>30u,\x1b[<u;",
            "none;\x1b[>8u,\x1b[<u;\x1b[>24u,\x1b[<u;\x1b[>31u,\x1b[<u",
        );
        for (label, got, want) in [
            ("alternates", alternates.as_str(), expected_alternates),
            ("controls", controls.as_str(), expected_controls),
            (
                "ctrl-c-phase",
                ctrl_c[0].as_str(),
                "\x1b[>3u,\x1b[<u=>\"c\":ctrl:release",
            ),
            ("ctrl-c-upper", ctrl_c[1].as_str(), "\x1b[>5u,\x1b[<u=>"),
            ("ctrl-c-alt", ctrl_c[2].as_str(), "\x1b[>5u,\x1b[<u=>"),
        ] {
            if got != want {
                return Err(format!("{label} mismatch:\n  got:  {got}\n  want: {want}"));
            }
        }
        Ok(())
    }

    let enabled = collect(Some(
        KittyFlags::REPORT_ALTERNATE_KEYS
            | KittyFlags::REPORT_EVENT_TYPES
            | KittyFlags::REPORT_ASSOCIATED_TEXT,
    ));
    let disabled = collect(None);
    if enabled.alternates != disabled.alternates {
        return Err("decoded alternate fields diverged across flag settings".into());
    }
    check(enabled)?;
    check(disabled)
}
