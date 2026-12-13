mod alternate;
mod box_observers;
mod children;
mod cleanup;
mod clear;
mod colors;
mod concurrent;
mod console;
mod coverage;
mod cursor_commit;
mod debug;
mod errors;
mod escapes;
mod exit_lifecycle;
mod flush;
mod flush_concurrent;
mod focus_identity;
mod focus_navigation;
mod frames;
mod geometry;
mod initial_streams;
mod input_chunks;
mod input_keys;
mod input_listeners;
mod input_priority;
mod kitty_events;
mod kitty_mode;
mod labels;
mod links;
mod paste;
mod pipe;
mod raw;
mod reader_live;
mod reader_order;
mod recovery;
mod refs;
mod render_string;
mod resume;
mod roles;
mod scenes;
mod scheduler;
mod scroll_bounds;
mod sessions;
mod states;
mod static_items;
mod static_style;
mod strings;
mod suspend;
mod sync;
mod transforms;
mod viewport;
mod width;
mod writers;

use std::{
    collections::BTreeMap,
    env,
    process::{Command, ExitCode},
};

const CASES: &[(&str, &str)] = &[
    (
        "components",
        "renderToString, Box, Text, Newline, Spacer, Transform",
    ),
    (
        "render-string",
        "renderToString static history, hook defaults, synchronous layout effects, later effects and error cleanup",
    ),
    (
        "children",
        "absent, empty, numeric and nested text, raw strings and invalid boxes",
    ),
    (
        "flex",
        "flex grow/shrink, percentage sizes, padding, margins, gaps and alignment",
    ),
    (
        "position",
        "absolute positioning, hidden boxes, flex wrap and reverse order",
    ),
    (
        "insets",
        "static containing blocks and style removal after mount",
    ),
    ("scroll", "overflow, content offsets and clipped wide cells"),
    (
        "scroll-bounds",
        "clamped scroll offsets from content and client sizes across Unicode clipping, shrink and resize",
    ),
    (
        "custom",
        "custom border parts, disabled edges and client bounds",
    ),
    (
        "metrics",
        "measureElement, useBoxMetrics and client dimensions",
    ),
    (
        "box-observers",
        "reactive bounds, duplicate IDs and skipped owner renders",
    ),
    (
        "geometry",
        "measurement availability, scroll offsets and static rows",
    ),
    (
        "refs",
        "mounted identity and measurements across keyed changes",
    ),
    (
        "window",
        "useWindowSize, per-axis fallbacks and resize notifications",
    ),
    (
        "escapes",
        "colon SGR across wraps and removal of ESC and C1 cursor controls",
    ),
    (
        "links",
        "OSC 8 hyperlinks across wraps, explicit newlines, wide cells, styles and truncation",
    ),
    (
        "transforms",
        "captured nested and outer transforms over styled and linked spans across wrapping and clipping",
    ),
    (
        "wrap",
        "multiline words, hard wrap, combining marks and wide glyphs",
    ),
    ("truncate", "start, middle and end truncation"),
    (
        "width",
        "zero, fractional and one-cell wrapping and truncation",
    ),
    (
        "palette",
        "named foregrounds and backgrounds, gray aliases and parent restoration",
    ),
    (
        "depth",
        "color conversion, nested resets and background padding at each color level",
    ),
    ("borders", "border styles, sides and colors"),
    (
        "spans",
        "nested text decorations, foreground and background colors",
    ),
    (
        "border-colors",
        "per-side foreground, background, dimming and removal",
    ),
    ("static", "Static, reactive children and final pipe output"),
    (
        "incremental",
        "changed cells, row removal, cursor-only and identical frames",
    ),
    (
        "keys",
        "useInput, usePaste, active handlers, modifiers, repeats, releases and Ctrl+C",
    ),
    (
        "input-chunks",
        "text runs, split controls, fragmented CSI/SS3 sequences, escape timeouts and terminal replies",
    ),
    (
        "input-keys",
        "logical text, handler replacement, arrows, navigation, deletion, control keys, shift inference and event phases",
    ),
    (
        "input-listeners",
        "active input filtering, nested subscription order, reactivation, callback replacement and raw mode balance",
    ),
    (
        "paste",
        "usePaste default active state, raw and bracketed mode lifecycle, fragmented paste markers, embedded controls and fallback to useInput",
    ),
    (
        "input-priority",
        "discrete keyboard update priority, callback, echo and deferred commit order during suspense and transitions",
    ),
    (
        "kitty",
        "kittyFlags, kittyModifiers and keyboard protocol push/pop",
    ),
    (
        "kitty-mode",
        "omitted, auto and enabled Kitty keyboard modes, 200 ms probe, cancellation and cleanup",
    ),
    (
        "kitty-events",
        "Kitty key phases, alternate keys, associated text and modifier/lock distinctions",
    ),
    (
        "focus",
        "useFocus, useFocusManager, autofocus, navigation and disabled or removed targets",
    ),
    (
        "focus-identity",
        "generated and explicit focus IDs, autofocus, targeted focus, order and raw mode",
    ),
    (
        "focus-navigation",
        "disabled focus traversal, programmatic next/previous/target calls, wraparound and Tab/Escape modifiers and phases",
    ),
    (
        "raw",
        "useStdin, configured bytes, subscriptions, shared raw mode, errors and restoration",
    ),
    (
        "tty",
        "render, useStdin, useWindowSize, raw mode, bracketed paste, resizes and cleanup",
    ),
    (
        "inline",
        "useCursor, scrollback, incremental rendering, rerender, clear and unmount",
    ),
    (
        "cursor-commit",
        "committed cursor updates across suspended renders, replacement and explicit clear",
    ),
    (
        "alternate",
        "alternate screen and terminal suspension/resumption",
    ),
    (
        "suspend",
        "useApp.suspendTerminal sync and async callbacks, mode release/restoration, silenced writes and input",
    ),
    (
        "resume",
        "useApp.suspendTerminal manual handle, repeated resume, repaint flush, scope disposal and nested rejection",
    ),
    (
        "recovery",
        "useApp.suspendTerminal failure recovery across callback errors, begin/end handoff write and raw-mode failures, next draw and final terminal state",
    ),
    (
        "buffers",
        "alternate screen eligibility, teardown writes, cursor and primary scrollback",
    ),
    (
        "viewport",
        "exact height, overflow, shrink, cursor, scrollback, alternate replay and resize",
    ),
    (
        "clear",
        "clear across pipe, debug, inline, incremental, fullscreen, alternate, reader and throttled unmount",
    ),
    (
        "static-style",
        "permanent group sizing, colors, direction, position and hidden batches",
    ),
    (
        "static-items",
        "Static slices, absolute indices, shrinking and keyed remounts",
    ),
    ("debug", "debug output and custom writers"),
    (
        "debug-updates",
        "debug writes and callbacks across identical renders, static history and exit",
    ),
    ("host-mode", "stdout TTY, CI and interactive overrides"),
    (
        "pipe",
        "piped permanent batches on commit, async lifetime, idle and explicit exit, final newlines and zero cursor controls",
    ),
    (
        "sync",
        "synchronized frame and writer boundaries in DEC mode 2026",
    ),
    (
        "initial-streams",
        "separate input readers and startup diagnostics for simultaneous sessions",
    ),
    (
        "sessions",
        "live output reuse warning, root rerender state retention, double cleanup and fresh remount",
    ),
    (
        "streams",
        "useStdout, useStderr, custom streams and logging during redraw",
    ),
    (
        "render",
        "onRender, maxFps, render metrics and delayed writes",
    ),
    (
        "flush",
        "waitUntilRenderFlush, effects, throttled output and delayed writer acknowledgement",
    ),
    (
        "flush-concurrent",
        "concurrent waitUntilRenderFlush across suspended updates, unmount, error exit, broken streams and post-exit calls",
    ),
    (
        "writers",
        "partial component writes, stream routing, resizing and cursor restoration",
    ),
    (
        "console",
        "patched console routing for stdout and stderr, opt-out, debug mode, restoration before cleanup and post-unmount behavior",
    ),
    ("clock", "useAnimation, frame limits and elapsed time"),
    (
        "scheduler",
        "shared animation deadlines, coalescing and unsubscribe",
    ),
    (
        "concurrent",
        "concurrent mount scheduling, interruptible transitions, deferred values and suspense",
    ),
    (
        "errors",
        "caught and uncaught render errors in normal and debug modes, error overview, context, source, stack and session failure",
    ),
    (
        "suspense",
        "concurrent updates and suspense fallback/resolution",
    ),
    ("exit", "useApp, waitUntilExit, results, errors and cleanup"),
    (
        "exit-lifecycle",
        "exit empty, typed values, errors, idle sessions and slow writer shutdown settlement",
    ),
    (
        "cleanup",
        "normal exit, signal exit and failed writer cleanup order, final result and duplicate restoration",
    ),
    (
        "labels",
        "box, text and transform labels, hidden subtrees, callbacks and permanent items",
    ),
    (
        "states",
        "ordered screen reader states and removal of the final field",
    ),
    ("roles", "all ARIA roles and direct parent suppression"),
    ("reader-mode", "INK_SCREEN_READER and explicit overrides"),
    (
        "reader-live",
        "reader wrapping, cursor handling and unthrottled output",
    ),
    (
        "reader-order",
        "reading order in rows, columns, root siblings, hidden ancestors and static announcements",
    ),
    (
        "accessibility",
        "useIsScreenReaderEnabled, visibility, labels, roles and state",
    ),
];

// [spec:dtui:req:parity.ink]
fn compare(transcript: &str) -> Vec<String> {
    let mut failures = vec![];
    let mut pending = BTreeMap::from_iter(CASES.iter().copied());
    for line in transcript.lines() {
        let mut fields = line.split('\t');
        let name = fields.next().unwrap();
        let Some(capability) = pending.remove(name) else {
            failures.push(format!("Unexpected or repeated comparison {name}"));
            continue;
        };
        match (fields.next(), fields.next(), fields.next()) {
            (Some(reference), Some(actual), None)
                if !["", "null", "undefined", "\"\"", "[]"].contains(&reference)
                    && reference == actual => {}
            (Some(reference), Some(actual), None) => failures.push(format!(
                "{name} ({capability})\n  Ink {reference}\n  Dioxus {actual}"
            )),
            _ => failures.push(format!("{name} failed to produce two observations")),
        }
    }
    for (name, capability) in pending {
        failures.push(format!("Missing {name} ({capability})"));
    }
    failures
}

const RUNNERS: &[(&str, fn() -> std::io::Result<()>)] = &[
    ("static-style", static_style::run),
    ("static-items", static_items::run),
    ("debug-updates", debug::run),
    ("errors", errors::run),
    ("children", children::run),
    ("width", width::run),
    ("palette", colors::palette),
    ("states", states::run),
    ("roles", roles::run),
    ("box-observers", box_observers::run),
    ("geometry", geometry::run),
    ("refs", refs::run),
    ("render-string", render_string::run),
    ("scheduler", scheduler::run),
    ("scroll-bounds", scroll_bounds::run),
    ("render", frames::run),
    ("flush", flush::run),
    ("flush-concurrent", flush_concurrent::run),
    ("exit-lifecycle", exit_lifecycle::run),
    ("exit-pty-idle", exit_lifecycle::run_pty_idle),
    ("cleanup", cleanup::run),
    ("cleanup-pty-signal", cleanup::run_pty_signal),
    ("initial-streams", initial_streams::run),
    ("sessions", sessions::run),
    ("input-chunks", input_chunks::run),
    ("input-keys", input_keys::run),
    ("kitty-mode", kitty_mode::run),
    ("kitty-events", kitty_events::run),
    ("input-listeners", input_listeners::run),
    ("paste", paste::run),
    ("input-priority", input_priority::run),
    ("writers", writers::run),
    ("console", console::run),
    ("buffers", alternate::run),
    ("viewport", viewport::run),
    ("clear", clear::run),
    ("suspend", suspend::run),
    ("resume", resume::run),
    ("recovery", recovery::run),
    ("sync", sync::run),
    ("raw", raw::run),
    ("focus-identity", focus_identity::run),
    ("focus-navigation", focus_navigation::run),
    ("labels", labels::run),
    ("links", links::run),
    ("transforms", transforms::run),
    ("reader-live", reader_live::run),
    ("reader-order", reader_order::run),
    ("concurrent", concurrent::run),
    ("cursor-commit", cursor_commit::run),
    ("pipe", pipe::run),
];

fn run_case(name: &str) -> std::io::Result<()> {
    if let Some((_, run)) = RUNNERS.iter().find(|&&(case, _)| case == name) {
        run()
    } else {
        scenes::run(name)
    }
}

// [spec:dtui:req:ink.verify]
fn run_parity(full: bool) -> std::io::Result<ExitCode> {
    let output = Command::new("node")
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/parity"))
        .env_remove("INK_SCREEN_READER")
        .env_remove("NO_COLOR")
        .env("FORCE_COLOR", "1")
        .arg("compare.mjs")
        .arg(env::current_exe()?)
        .arg(
            CASES
                .iter()
                .map(|(_, description)| description.replace(',', ""))
                .collect::<Vec<_>>()
                .join(" "),
        )
        .output()?;
    let errors = String::from_utf8_lossy(&output.stderr);
    eprint!("{}", errors.replace("\x1b[?25h", ""));
    let failures = compare(&String::from_utf8_lossy(&output.stdout));
    for failure in &failures {
        eprintln!("{failure}");
    }
    if !output.status.success() || !failures.is_empty() {
        eprintln!(
            "Ink scene comparison failed with {} discrepancies in {} cases",
            failures.len(),
            CASES.len()
        );
        return Ok(ExitCode::FAILURE);
    }
    println!("All {} Ink 8.0.0 scene comparisons passed", CASES.len());
    let replay = Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/parity/replay.py"
        ))
        .status()?;
    if !replay.success() {
        return Ok(ExitCode::FAILURE);
    }
    let gaps = coverage::gaps()?;
    if !gaps.is_empty() {
        println!("Full parity remains open for {} inventory rows", gaps.len());
        if full {
            for gap in gaps {
                eprintln!("{gap}");
            }
            return Ok(ExitCode::FAILURE);
        }
    }
    Ok(ExitCode::SUCCESS)
}
fn main() -> std::io::Result<ExitCode> {
    let full = match env::args().nth(1).as_deref() {
        Some("--full") => true,
        None => false,
        Some(name) => {
            run_case(name)?;
            return Ok(ExitCode::SUCCESS);
        }
    };
    run_parity(full)
}

// [spec:dtui:req:parity.ink/test]
#[test]
fn parity_rejects_gaps_and_differences() -> Result<(), String> {
    struct Report {
        name: &'static str,
        errors: usize,
    }
    fn check_variant(name: &'static str, transcript: &str) -> Report {
        Report {
            name,
            errors: compare(transcript).len(),
        }
    }
    fn assert_result(Report { name, errors }: Report) -> Result<(), String> {
        if errors != usize::from(name != "complete") {
            return Err(format!("{name} returned {errors} discrepancies"));
        }
        Ok(())
    }

    let samples: String = CASES
        .iter()
        .map(|(name, _)| format!("{name}\t1\t1\n"))
        .collect();
    let (_, incomplete) = samples.split_once('\n').unwrap();
    for (name, sample) in [
        ("complete", samples.clone()),
        ("missing", incomplete.to_owned()),
        ("different", samples.replacen("\t1\n", "\t2\n", 1)),
        ("duplicate", format!("{samples}keys\t1\t1\n")),
        ("null", samples.replacen("1\t1", "null\tnull", 1)),
        ("unknown", format!("{samples}extra\t1\t1\n")),
        ("malformed", samples.replacen("1\t1", "1", 1)),
    ] {
        assert_result(check_variant(name, &sample))?;
    }
    Ok(())
}

// [spec:dtui:req:ink.verify/test]
#[test]
fn inventory_has_no_gaps_and_matches_docs() -> Result<(), String> {
    use std::collections::BTreeSet;
    use std::path::Path;

    struct DocAudit {
        file: &'static str,
        missing: Vec<String>,
        extra: Vec<String>,
    }

    fn audit_doc(file: &'static str, expected: BTreeSet<String>) -> Result<DocAudit, String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("docs/ink-8")
            .join(file);
        let text = std::fs::read_to_string(&path).map_err(|err| format!("{file}: {err}"))?;
        let actual: BTreeSet<String> = text
            .split("<a name=\"")
            .skip(1)
            .filter_map(|part| part.split_once("\"></a>").map(|(name, _)| name.to_owned()))
            .collect();
        Ok(DocAudit {
            file,
            missing: expected.difference(&actual).cloned().collect(),
            extra: actual.difference(&expected).cloned().collect(),
        })
    }

    fn require_exact(audit: Result<DocAudit, String>) -> Result<(), String> {
        let audit = audit?;
        if !audit.missing.is_empty() || !audit.extra.is_empty() {
            return Err(format!(
                "{} drift: missing={:?} extra={:?}",
                audit.file, audit.missing, audit.extra
            ));
        }
        Ok(())
    }

    let gaps = coverage::gaps().map_err(|err| err.to_string())?;
    if !gaps.is_empty() {
        return Err(format!("open inventory rows remain: {gaps:?}"));
    }

    let registered: BTreeSet<String> = CASES.iter().map(|&(name, _)| name.to_owned()).collect();
    let observations: BTreeSet<String> = (1..=124).map(|n| format!("s{n:03}")).collect();
    for (file, expected) in [("cases.md", registered), ("observations.md", observations)] {
        require_exact(audit_doc(file, expected))?;
    }
    Ok(())
}
