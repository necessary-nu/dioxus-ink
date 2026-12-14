use crate::{
    ACCENT, ACTION, BORDER, BokstavCode, CODE_BG, CODE_CHROME, CYAN, GROUND, OK, SOFT, SUBTLE,
    SYNTAX_FN, SYNTAX_KW, SYNTAX_STR, SYNTAX_TYPE,
    engine::{
        CHUNK_BYTES, COMMANDS, ComposerState, DEMO_STREAM_MD, MarkdownStream, Mode, Screen,
        bokstav_markdown_theme, build_markdown_response, filtered_commands,
    },
};
use dioxus_ink::prelude::*;
use std::{io, time::Duration};

fn mount_view(columns: usize, rows: usize) -> io::Result<Renderer<io::Sink>> {
    Renderer::mount(
        VirtualDom::new(BokstavCode),
        io::sink(),
        Options {
            columns,
            rows,
            exit_on_ctrl_c: false,
            ..Options::default()
        },
    )
}

fn click<W: io::Write>(view: &mut Renderer<W>, x: usize, y: usize) -> io::Result<()> {
    view.input(Input::Mouse(Mouse::down(MouseButton::Left, x, y)))?;
    view.input(Input::Mouse(Mouse::up(MouseButton::Left, x, y)))
}

fn drag<W: io::Write>(
    view: &mut Renderer<W>,
    from: (usize, usize),
    to: (usize, usize),
) -> io::Result<()> {
    view.input(Input::Mouse(Mouse::down(MouseButton::Left, from.0, from.1)))?;
    view.input(Input::Mouse(Mouse {
        kind: MouseKind::Drag(MouseButton::Left),
        x: to.0,
        y: to.1,
        shift: false,
        ctrl: false,
        meta: false,
    }))?;
    view.input(Input::Mouse(Mouse::up(MouseButton::Left, to.0, to.1)))
}

fn type_text(view: &mut Renderer<io::Sink>, text: &str) -> io::Result<()> {
    for ch in text.chars() {
        view.input(Input::Key(Key::press(KeyCode::Char(ch))))?;
    }
    Ok(())
}

fn shift_tab() -> Key {
    let mut key = Key::press(KeyCode::Tab);
    key.shift = true;
    key
}

fn ctrl_key(ch: char) -> Key {
    let mut key = Key::press(KeyCode::Char(ch));
    key.ctrl = true;
    key
}

fn alt_key(ch: char) -> Key {
    let mut key = Key::press(KeyCode::Char(ch));
    key.meta = true;
    key
}

#[test]
fn screen_mode_theme_and_command_helpers() {
    assert_eq!(Screen::from_arg("1"), Some(Screen::Welcome));
    assert_eq!(Screen::from_arg("welcome"), Some(Screen::Welcome));
    assert_eq!(Screen::from_arg("2"), Some(Screen::Session));
    assert_eq!(Screen::from_arg("session"), Some(Screen::Session));
    assert_eq!(Screen::from_arg("3"), Some(Screen::Approval));
    assert_eq!(Screen::from_arg("approval"), Some(Screen::Approval));
    assert_eq!(Screen::from_arg("4"), Some(Screen::Palette));
    assert_eq!(Screen::from_arg("palette"), Some(Screen::Palette));
    assert_eq!(Screen::from_arg("5"), Some(Screen::Model));
    assert_eq!(Screen::from_arg("model"), Some(Screen::Model));
    assert_eq!(Screen::from_arg("ask"), Some(Screen::Question));
    assert_eq!(Screen::from_arg("network"), Some(Screen::NetworkApproval));
    assert_eq!(Screen::from_arg("subagent"), Some(Screen::SubagentSession));
    assert_eq!(Screen::from_arg("rewind"), Some(Screen::Rewind));
    assert_eq!(Screen::from_arg("resume"), Some(Screen::Resume));
    assert_eq!(Screen::from_arg("tasks"), Some(Screen::Tasks));
    assert_eq!(Screen::from_arg("mcp"), Some(Screen::Mcp));
    assert_eq!(Screen::from_arg("status"), Some(Screen::Status));
    assert_eq!(Screen::from_arg("other"), None);

    assert_eq!(Mode::Plan.next(), Mode::AcceptEdits);
    assert_eq!(Mode::AcceptEdits.next(), Mode::Approval);
    assert_eq!(Mode::Approval.next(), Mode::Plan);

    let theme = bokstav_markdown_theme();
    assert_eq!(theme.text_fg.as_deref(), Some(SOFT));
    assert_eq!(theme.surface_bg.as_deref(), Some(GROUND));
    assert_eq!(theme.code_block_bg.as_deref(), Some(CODE_BG));
    assert_eq!(theme.code_block_header_bg.as_deref(), Some(CODE_CHROME));
    assert_eq!(theme.syntax_keyword.as_deref(), Some(SYNTAX_KW));
    assert_eq!(theme.syntax_function.as_deref(), Some(SYNTAX_FN));
    assert_eq!(theme.syntax_type.as_deref(), Some(SYNTAX_TYPE));
    assert_eq!(theme.syntax_string.as_deref(), Some(SYNTAX_STR));
    assert_eq!(theme.headings[0].as_deref(), Some(ACCENT));
    assert_eq!(theme.headings[1].as_deref(), Some(ACTION));
    assert_eq!(theme.inline_code_fg.as_deref(), Some(CYAN));
    assert_eq!(theme.inline_code_bg, None);
    assert_eq!(theme.table_border.as_deref(), Some(BORDER));
    assert_eq!(theme.task_checked.as_deref(), Some(OK));
    assert_eq!(theme.task_unchecked.as_deref(), Some(SUBTLE));
    assert_eq!(theme.alert_tip.as_deref(), Some(OK));

    assert_eq!(filtered_commands("/de").len(), 1);
    assert_eq!(filtered_commands("/de")[0].cmd, "/demo");
    assert_eq!(filtered_commands("/").len(), COMMANDS.len());
    assert_eq!(filtered_commands("/zzz").len(), COMMANDS.len());

    assert!(build_markdown_response("demo please").contains("apply_delta"));
    assert!(build_markdown_response("demo please").contains(":fn countdown"));
    assert!(build_markdown_response("hello").contains("hello"));
}

#[test]
fn composer_editing_cursor_and_paste() {
    let mut composer = ComposerState::new("ab");
    composer.move_left();
    composer.insert_char('X');
    assert_eq!(composer.text, "aXb");
    assert_eq!(composer.split_at_cursor(), ("aX", "b", ""));

    composer.move_right();
    assert_eq!(composer.split_at_cursor(), ("aXb", " ", ""));

    composer.move_left();
    composer.backspace();
    assert_eq!(composer.text, "ab");

    composer.delete();
    assert_eq!(composer.text, "a");

    composer.insert_str("bc\nd\re");
    assert_eq!(composer.text, "abc d e");

    composer.clear();
    assert!(composer.text.is_empty());
    assert_eq!(composer.cursor, 0);
}

#[test]
fn markdawn_stream_emits_provisional_and_commits_blocks() {
    let mut stream = MarkdownStream::new(DEMO_STREAM_MD);
    assert!(!stream.finished);
    assert!(stream.blocks.is_empty());

    assert!(stream.step(CHUNK_BYTES));
    assert!(!stream.blocks.is_empty());
    assert!(stream.provisional_count() >= 1);

    let first_len = stream.blocks.len();
    stream.finish_all();
    assert!(stream.finished);
    assert!(!stream.step(CHUNK_BYTES));
    assert!(!stream.finish());
    assert_eq!(stream.provisional_count(), 0);
    assert!(stream.blocks.len() > first_len);
    assert!(stream.approx_tokens() > 20);
}

#[test]
fn welcome_layout_mode_cycle_alt_shortcuts_and_paste() -> io::Result<()> {
    let mut view = mount_view(136, 38)?;
    let welcome = view.frame.plain();
    assert!(welcome.contains("bokstav / ~/git/necessary/bokstav"));
    assert!(welcome.contains("╭─── Bokstav Code v0.4.0 "));
    assert!(welcome.contains("Welcome back, Brendan"));
    assert!(welcome.contains("Try interactive streaming"));
    assert!(welcome.contains("▸ plan mode"));
    assert!(welcome.contains("Iosevka · 136×38"));

    view.input(Input::Key(shift_tab()))?;
    assert!(view.frame.plain().contains("▸▸ accept edits"));
    view.input(Input::Key(shift_tab()))?;
    assert!(view.frame.plain().contains("▲ approval"));
    view.input(Input::Key(shift_tab()))?;
    assert!(view.frame.plain().contains("▸ plan mode"));

    // Typing a prompt starting with 'q' or digits must never quit or jump screens.
    type_text(&mut view, "query 2 tables")?;
    assert!(view.frame.plain().contains("query 2 tables"));
    assert!(!view.exited());

    view.input(Input::Key(Key::press(KeyCode::Home)))?;
    view.input(Input::Key(Key::press(KeyCode::Delete)))?;
    assert!(view.frame.plain().contains("uery 2 tables"));

    view.input(Input::Key(Key::press(KeyCode::End)))?;
    view.input(Input::Paste(" now\nplease".to_owned()))?;
    assert!(view.frame.plain().contains("uery 2 tables now please"));

    view.input(Input::Key(ctrl_key('u')))?;
    assert!(view.frame.plain().contains("Ask Bokstav anything"));

    view.input(Input::Key(alt_key('3')))?;
    assert!(view.frame.plain().contains("Bash command"));
    view.input(Input::Key(alt_key('1')))?;
    assert!(view.frame.plain().contains("Welcome back, Brendan"));

    view.input(Input::Key(ctrl_key('q')))?;
    assert!(view.exited());

    view.unmount()?;
    Ok(())
}

#[test]
fn streaming_markdawn_turn_queue_and_esc_cancel() -> io::Result<()> {
    let mut view = mount_view(136, 38)?;

    type_text(&mut view, "Explain how streaming works")?;
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;

    let started = view.frame.plain();
    assert!(started.contains("Explain how streaming works"));
    assert!(started.contains("Streaming markdawn…"));
    assert!(started.contains("▊"));

    type_text(&mut view, "queued follow up")?;
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    let queued = view.frame.plain();
    assert!(queued.contains("1 queued"));
    assert!(queued.contains("Queued prompt"));

    for step in 1..=8u64 {
        view.tick(Duration::from_millis(step * 45))?;
    }
    let next_turn = view.frame.plain();
    assert!(next_turn.contains("queued follow up"));
    assert!(next_turn.contains("3 turns"));

    type_text(&mut view, "keep this draft")?;
    view.input(Input::Key(Key::press(KeyCode::Escape)))?;
    let cancelled = view.frame.plain();
    assert!(cancelled.contains("Turn cancelled via Esc — draft & queue preserved"));
    assert!(cancelled.contains("keep this draft"));

    view.input(Input::Key(Key::press(KeyCode::PageUp)))?;
    assert!(view.frame.plain().contains("↑ scroll"));
    view.input(Input::Key(Key::press(KeyCode::PageDown)))?;

    view.unmount()?;
    Ok(())
}

#[test]
fn session_tools_toggle_and_slash_commands() -> io::Result<()> {
    let mut view = mount_view(136, 38)?;
    view.input(Input::Key(Key::press(KeyCode::Function(2))))?;

    let session = view.frame.plain();
    assert!(session.contains("crates/bokstav-client/src/session.rs"));
    assert!(session.contains("Action::PreserveDraft"));

    view.input(Input::Key(ctrl_key('o')))?;
    assert!(view.frame.plain().contains("2 tool calls collapsed"));

    view.input(Input::Key(ctrl_key('u')))?;
    type_text(&mut view, "/de")?;
    let palette = view.frame.plain();
    assert!(palette.contains("◈ nplan client.tui"));
    assert!(palette.contains("❯ /demo"));

    view.input(Input::Key(Key::press(KeyCode::Tab)))?;
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    for step in 1..=140u64 {
        view.tick(Duration::from_millis(step * 45))?;
    }
    let bottom = view.frame.plain();
    assert!(bottom.contains("[1]") && bottom.contains("[2]"));
    assert!(bottom.contains("Done ·"));

    for _ in 0..8 {
        view.input(Input::Key(Key::press(KeyCode::PageUp)))?;
    }
    let mid = view.frame.plain();
    assert!(mid.contains("↑ scroll"));

    type_text(&mut view, "/clear")?;
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    assert!(view.frame.plain().contains("Welcome back, Brendan"));

    type_text(&mut view, "/")?;
    assert!(view.frame.plain().contains("◈ nplan client.tui"));
    view.input(Input::Key(Key::press(KeyCode::Backspace)))?;
    assert!(view.frame.plain().contains("Welcome back, Brendan"));

    type_text(&mut view, "/approve")?;
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    assert!(view.frame.plain().contains("Bash command"));

    view.unmount()?;
    Ok(())
}

#[test]
fn approval_gate_confirm_reject_and_compact_viewport() -> io::Result<()> {
    let mut view = mount_view(136, 38)?;
    type_text(&mut view, "Run fixture suite")?;
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;

    let gate = view.frame.plain();
    assert!(gate.contains("Bash command"));
    assert!(gate.contains("./x fixtures && ./x integration"));
    assert!(gate.contains("❯ 1. Yes"));

    view.input(Input::Key(Key::press(KeyCode::Char('3'))))?;
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    assert!(
        view.frame
            .plain()
            .contains("Cancelled — waiting for instructions")
    );

    view.input(Input::Key(Key::press(KeyCode::Escape)))?;
    assert!(view.frame.plain().contains("Rejected (Esc)"));

    view.input(Input::Key(Key::press(KeyCode::Char('2'))))?;
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    for step in 61..=110u64 {
        view.tick(Duration::from_millis(step * 45))?;
    }
    let after = view.frame.plain();
    assert!(after.contains("Wire Fixtures & Integration Complete"));
    assert!(after.contains("sdk::integration"));

    let compact = mount_view(100, 30)?;
    let plain = compact.frame.plain();
    assert_eq!(compact.frame.rows.len(), 30);
    assert!(plain.contains("Bokstav Code v0.4.0"));
    assert!(plain.contains("Iosevka · 100×30"));
    assert!(plain.contains("▸ plan mode"));
    compact.unmount()?;
    view.unmount()?;
    Ok(())
}

#[test]
fn markdawn_stream_handles_multibyte_boundaries_and_cancel() {
    let md = "## Café — streaming…\n\n- **✓** `a → b` with *unicode* — ok\n";
    let mut stream = MarkdownStream::new(md);
    let mut steps = 0;
    while !stream.finished {
        assert!(stream.step(3));
        steps += 1;
        assert!(steps < 100);
    }
    assert_eq!(stream.provisional_count(), 0);
    assert!(stream.blocks.len() >= 2);
    assert!(stream.approx_tokens() > 5);

    let mut cancelled = MarkdownStream::new(DEMO_STREAM_MD);
    assert!(cancelled.step(20));
    assert!(!cancelled.finished);
    assert!(cancelled.finish());
    assert!(cancelled.finished);
    assert_eq!(cancelled.provisional_count(), 0);
}

#[test]
fn composer_handles_utf8_cursor_navigation_and_deletion() {
    let mut composer = ComposerState::new("❯ café");
    composer.move_left();
    composer.move_left();
    composer.insert_char('—');
    assert_eq!(composer.text, "❯ ca—fé");

    composer.backspace();
    assert_eq!(composer.text, "❯ café");

    composer.move_right();
    composer.delete();
    assert_eq!(composer.text, "❯ caf");

    composer.cursor = 0;
    composer.backspace();
    assert_eq!(composer.text, "❯ caf");

    composer.delete();
    assert_eq!(composer.text, " caf");

    composer.set("reset");
    assert_eq!(composer.text, "reset");
    assert_eq!(composer.cursor, 5);
}

#[test]
fn palette_navigation_wrap_escape_and_ctrl_u() -> io::Result<()> {
    let mut view = mount_view(136, 38)?;
    view.input(Input::Key(Key::press(KeyCode::Function(4))))?;

    let initial = view.frame.plain();
    assert!(initial.contains("◈ nplan client.tui"));
    assert!(initial.contains("❯ /demo"));

    view.input(Input::Key(Key::press(KeyCode::Up)))?;
    assert!(view.frame.plain().contains("❯ /clear"));

    view.input(Input::Key(Key::press(KeyCode::Down)))?;
    assert!(view.frame.plain().contains("❯ /demo"));

    view.input(Input::Key(Key::press(KeyCode::Down)))?;
    assert!(view.frame.plain().contains("❯ /plan"));

    view.input(Input::Key(ctrl_key('u')))?;
    assert!(
        view.frame
            .plain()
            .contains("crates/bokstav-client/src/session.rs")
    );

    view.input(Input::Key(Key::press(KeyCode::Function(4))))?;
    view.input(Input::Key(Key::press(KeyCode::Escape)))?;
    assert!(
        view.frame
            .plain()
            .contains("crates/bokstav-client/src/session.rs")
    );

    view.unmount()?;
    Ok(())
}

#[test]
fn approval_ignores_composer_input_and_wraps_selection() -> io::Result<()> {
    let mut view = mount_view(136, 38)?;
    view.input(Input::Key(Key::press(KeyCode::Function(3))))?;

    view.input(Input::Paste("ignored paste".to_owned()))?;
    type_text(&mut view, "abc")?;
    assert!(!view.frame.plain().contains("ignored paste"));

    view.input(Input::Key(Key::press(KeyCode::Up)))?;
    assert!(
        view.frame
            .plain()
            .contains("❯ 3. No, and tell Bokstav what to do differently")
    );

    view.input(Input::Key(Key::press(KeyCode::Down)))?;
    assert!(view.frame.plain().contains("❯ 1. Yes"));

    view.input(Input::Key(Key::press(KeyCode::Char('1'))))?;
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    assert!(
        view.frame
            .plain()
            .contains("Approved once · running ./x fixtures")
    );

    view.unmount()?;
    Ok(())
}

#[test]
fn live_resize_reflows_streaming_markdawn_layout() -> io::Result<()> {
    let mut view = mount_view(136, 38)?;
    type_text(&mut view, "/demo")?;
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;

    for step in 1..=140u64 {
        view.tick(Duration::from_millis(step * 45))?;
    }
    assert!(view.frame.plain().contains("[1]") && view.frame.plain().contains("Caution"));

    view.resize(96, 28)?;
    let narrow = view.frame.plain();
    assert_eq!(view.frame.rows.len(), 28);
    assert!(narrow.contains("bokstav / bokstav"));
    assert!(narrow.contains("▸▸ accept edits"));

    view.resize(136, 38)?;
    view.render()?;
    let wide = view.frame.plain();
    assert_eq!(view.frame.rows.len(), 38);
    assert!(wide.contains("[1]") && wide.contains("Caution"));

    view.unmount()?;
    Ok(())
}

#[test]
fn session_engine_tick_and_release_key_guards() -> io::Result<()> {
    let mut view = mount_view(136, 38)?;

    let mut release = shift_tab();
    release.kind = KeyKind::Release;
    view.input(Input::Key(release))?;
    assert!(view.frame.plain().contains("▸ plan mode"));

    view.tick(Duration::from_millis(90))?;
    assert!(view.frame.plain().contains("Welcome back, Brendan"));

    view.input(Input::Key(alt_key('2')))?;
    assert!(
        view.frame
            .plain()
            .contains("crates/bokstav-client/src/session.rs")
    );

    view.input(Input::Key(alt_key('4')))?;
    assert!(view.frame.plain().contains("◈ nplan client.tui"));

    view.unmount()?;
    Ok(())
}

fn find_cell(frame: &dioxus_ink::Frame, needle: &str) -> (usize, usize) {
    for (y, row) in frame.rows.iter().enumerate() {
        let line: String = row.iter().map(|c| c.symbol.as_str()).collect();
        if let Some(byte_x) = line.find(needle) {
            let x = line[..byte_x].chars().count();
            return (x, y);
        }
    }
    panic!("could not find {needle:?} in frame:\n{}", frame.plain());
}

#[test]
fn mouse_clicks_and_wheel_controls() -> io::Result<()> {
    let mut view = mount_view(136, 38)?;

    let (mx, my) = find_cell(&view.frame, "▸ plan mode");
    click(&mut view, mx + 2, my)?;
    assert!(view.frame.plain().contains("▸▸ accept edits"));

    type_text(&mut view, "hello world")?;
    let (cx, cy) = find_cell(&view.frame, "hello world");
    click(&mut view, cx + 5, cy)?;
    view.input(Input::Key(Key::press(KeyCode::Char('!'))))?;
    assert!(view.frame.plain().contains("hello! world"));

    let (px, py) = find_cell(&view.frame, "nplan: 4 ready");
    click(&mut view, px + 1, py)?;
    assert!(view.frame.plain().contains("◈ nplan client.tui"));

    view.input(Input::Mouse(Mouse::scroll_down(10, 10)))?;
    assert!(view.frame.plain().contains("❯ /plan"));
    view.input(Input::Mouse(Mouse::scroll_up(10, 10)))?;
    assert!(view.frame.plain().contains("❯ /demo"));

    let (dx, dy) = find_cell(&view.frame, "❯ /demo");
    click(&mut view, dx + 1, dy)?;
    for step in 1..=140u64 {
        view.tick(Duration::from_millis(step * 45))?;
    }
    assert!(view.frame.plain().contains("[1]") && view.frame.plain().contains("Caution"));
    assert!(view.frame.plain().contains("2 turns"));

    let mut saw_silo_preview = false;
    let mut saw_rust_preview = false;
    let mut saw_hidden_countdown = false;
    let mut saw_math = false;
    let mut saw_table = false;
    let mut saw_defs = false;
    let mut saw_nested_list = false;
    let mut saw_alerts = [false; 5];
    for _ in 0..80 {
        let text = view.frame.plain();
        saw_silo_preview |= text.contains(":fn describe");
        saw_rust_preview |= text.contains("pub fn apply_delta");
        saw_hidden_countdown |= text.contains(":fn countdown");
        saw_math |= text.contains("\\int_{-\\infty}");
        saw_table |= text.contains("Multi-Alignment GFM Table") && text.contains("日本語");
        saw_defs |= text.contains("CorrelationId") && text.contains("OSC 52");
        saw_nested_list |= text.contains("42.") && text.contains("▪");
        saw_alerts[0] |= text.contains("ℹ Note");
        saw_alerts[1] |= text.contains("✦ Tip");
        saw_alerts[2] |= text.contains("◆ Important");
        saw_alerts[3] |= text.contains("▲ Warning");
        saw_alerts[4] |= text.contains("✖ Caution");
        view.input(Input::Mouse(Mouse::scroll_up(20, 10)))?;
    }
    assert!(
        saw_silo_preview,
        "collapsed Silo block should show first 5 lines"
    );
    assert!(
        saw_rust_preview,
        "collapsed Rust block should show first 5 lines"
    );
    assert!(
        !saw_hidden_countdown,
        "code blocks should be collapsed to 5 lines until expanded"
    );
    assert!(saw_math, "demo should render display math block");
    assert!(saw_table, "demo should render aligned GFM table with CJK");
    assert!(saw_defs, "demo should render definition lists");
    assert!(
        saw_nested_list,
        "demo should render 3-level bullets and ordered start 42"
    );
    assert!(
        saw_alerts.iter().all(|&seen| seen),
        "demo should render all 5 alert kinds: {saw_alerts:?}"
    );
    assert!(view.frame.plain().contains("↑ scroll"));

    let (tx, ty) = find_cell(&view.frame, "Thought for 2.4s");
    click(&mut view, tx + 2, ty)?;
    assert!(view.frame.plain().contains("2 tool calls collapsed"));

    let (bx, by) = find_cell(&view.frame, "↓ bottom");
    click(&mut view, bx + 2, by)?;
    assert!(view.frame.plain().contains("[1]") && view.frame.plain().contains("Caution"));

    view.input(Input::Key(Key::press(KeyCode::Function(3))))?;
    let (ax, ay) = find_cell(&view.frame, "2. Yes, and don't ask again");
    click(&mut view, ax + 3, ay)?;
    for step in 141..=200u64 {
        view.tick(Duration::from_millis(step * 45))?;
    }
    assert!(
        view.frame
            .plain()
            .contains("Wire Fixtures & Integration Complete")
    );

    let (hx, hy) = find_cell(&view.frame, "bokstav");
    click(&mut view, hx + 1, hy)?;
    assert!(view.frame.plain().contains("Welcome back, Brendan"));

    view.unmount()?;
    Ok(())
}

#[test]
fn code_blocks_fold_and_drag_select_copies_osc52() -> io::Result<()> {
    let mut out = Vec::new();
    let mut view = Renderer::mount(
        VirtualDom::new(BokstavCode),
        &mut out,
        Options {
            columns: 136,
            rows: 38,
            interactive: true,
            stdout_is_tty: true,
            max_fps: 0,
            exit_on_ctrl_c: false,
            ..Options::default()
        },
    )?;

    for ch in "/demo".chars() {
        view.input(Input::Key(Key::press(KeyCode::Char(ch))))?;
    }
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    for step in 1..=140u64 {
        view.tick(Duration::from_millis(step * 45))?;
    }

    for _ in 0..60 {
        if view.frame.plain().contains("▸ Show all 33 lines") {
            break;
        }
        view.input(Input::Mouse(Mouse::scroll_up(20, 10)))?;
    }
    assert!(view.frame.plain().contains("▸ Show all 33 lines"));
    assert!(!view.frame.plain().contains(":fn countdown"));

    let (copy_x, copy_y) = find_cell(&view.frame, "·  copy");
    click(&mut view, copy_x + 4, copy_y)?;
    assert!(
        view.frame
            .plain()
            .contains("Copied 33 lines (silo) to clipboard")
    );

    let (ex_x, ex_y) = find_cell(&view.frame, "▸ Show all 33 lines");
    click(&mut view, ex_x + 2, ex_y)?;
    let mut saw_countdown = view.frame.plain().contains(":fn countdown");
    let mut saw_collapse = view.frame.plain().contains("▾ Collapse (33 lines)");
    for _ in 0..12 {
        if saw_countdown && saw_collapse {
            break;
        }
        view.input(Input::Mouse(Mouse::scroll_down(20, 10)))?;
        saw_countdown |= view.frame.plain().contains(":fn countdown");
        saw_collapse |= view.frame.plain().contains("▾ Collapse (33 lines)");
    }
    assert!(
        saw_countdown,
        "expanding Silo block should reveal :fn countdown"
    );
    assert!(
        saw_collapse,
        "expanded Silo block should show Collapse toggle"
    );

    let (col_x, col_y) = find_cell(&view.frame, "▾ Collapse (33 lines)");
    click(&mut view, col_x + 2, col_y)?;
    assert!(view.frame.plain().contains("▸ Show all 33 lines"));

    view.input(Input::Key(ctrl_key('e')))?;
    assert!(view.frame.plain().contains("Expanded 2 code blocks"));
    view.input(Input::Key(ctrl_key('e')))?;
    assert!(
        view.frame
            .plain()
            .contains("Collapsed 2 code blocks to 5 lines")
    );

    let (sx, sy) = find_cell(&view.frame, "Multi-Alignment GFM Table");
    drag(&mut view, (sx, sy), (sx + 24, sy))?;
    assert!(view.frame.plain().contains("Copied 25 chars to clipboard"));
    assert!(!view.exited());

    view.input(Input::Key(ctrl_key('c')))?;
    assert!(
        !view.exited(),
        "Ctrl+C with active selection should copy, not quit"
    );
    view.input(Input::Key(ctrl_key('c')))?;
    assert!(
        view.exited(),
        "Ctrl+C with no selection should exit cleanly"
    );

    view.unmount()?;
    let raw = String::from_utf8(out).unwrap();
    assert!(raw.contains(&dioxus_ink::osc52_copy("Multi-Alignment GFM Table")));
    assert!(raw.contains("\x1b]52;c;"));
    Ok(())
}

#[test]
fn demo_emits_mathml_and_image_sixel_and_kitty() -> io::Result<()> {
    for (protocol, tag, expected_seq) in [
        (GraphicsProtocol::Sixel, "· sixel", "\x1bP0;1;0q\"1;1;"),
        (GraphicsProtocol::Kitty, "· kitty", "\x1b_Ga=T,f=32,"),
    ] {
        let mut out = Vec::new();
        let mut view = Renderer::mount(
            VirtualDom::new(BokstavCode),
            &mut out,
            Options {
                columns: 136,
                rows: 38,
                interactive: true,
                stdout_is_tty: true,
                max_fps: 0,
                exit_on_ctrl_c: false,
                graphics: protocol,
                ..Options::default()
            },
        )?;
        assert!(view.frame.plain().contains(tag));
        for ch in "/demo".chars() {
            view.input(Input::Key(Key::press(KeyCode::Char(ch))))?;
        }
        view.input(Input::Key(Key::press(KeyCode::Enter)))?;
        for step in 1..=140u64 {
            view.tick(Duration::from_millis(step * 45))?;
        }
        let mut seen_ids = std::collections::BTreeSet::new();
        let mut saw_inline_row = false;
        let mut saw_image_header = false;
        for _ in 0..80 {
            for placement in &view.frame.graphics {
                seen_ids.insert(placement.image.id());
                if placement.rows == 1 {
                    saw_inline_row = true;
                }
            }
            saw_image_header |= view
                .frame
                .plain()
                .contains("image · Bokstav frame latency curve");
            view.input(Input::Mouse(Mouse::scroll_up(20, 10)))?;
        }
        assert!(
            seen_ids.len() >= 9,
            "expected block + inline math & SVG graphics for {protocol:?}, saw {}",
            seen_ids.len()
        );
        assert!(saw_inline_row, "expected 1-row inline math/image graphics");
        assert!(saw_image_header, "expected SVG image card header");
        view.unmount()?;
        let raw = String::from_utf8(out).unwrap();
        assert!(
            raw.contains(expected_seq),
            "expected {expected_seq:?} for {protocol:?}"
        );
        if protocol == GraphicsProtocol::Sixel {
            assert!(
                raw.contains("#0;2;11;12;24"),
                "expected exact #1c1e3d background pinned at Sixel slot 0"
            );
        }
    }
    Ok(())
}

#[test]
fn runtime_screens_slash_commands_and_interactions() -> io::Result<()> {
    let mut view = mount_view(136, 38)?;

    view.input(Input::Key(Key::press(KeyCode::Function(5))))?;
    assert!(view.frame.plain().contains("Model & Provider"));
    assert!(view.frame.plain().contains("Claude Opus 4.6"));
    view.input(Input::Key(Key::press(KeyCode::Tab)))?;
    assert!(view.frame.plain().contains("GPT-5.3 Codex"));
    view.input(Input::Key(Key::press(KeyCode::Right)))?;
    assert!(view.frame.plain().contains("[max]"));
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    assert!(view.frame.plain().contains("gpt-5.3-codex"));

    view.input(Input::Key(Key::press(KeyCode::Function(6))))?;
    assert!(view.frame.plain().contains("Which rewind options"));
    view.input(Input::Key(Key::press(KeyCode::Char(' '))))?;
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    assert!(view.frame.plain().contains("2. Snapshot timing"));
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    assert!(view.frame.plain().contains("Submitted answers"));

    view.input(Input::Key(Key::press(KeyCode::Function(7))))?;
    assert!(view.frame.plain().contains("api.github.com:443"));
    assert!(view.frame.plain().contains("high risk"));
    view.input(Input::Key(Key::press(KeyCode::Char('e'))))?;
    assert!(view.frame.plain().contains("write_to_repo: true"));
    view.input(Input::Key(Key::press(KeyCode::Char('2'))))?;
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    assert!(view.frame.plain().contains("Allowed api.github.com:443"));

    view.input(Input::Key(Key::press(KeyCode::Function(8))))?;
    assert!(view.frame.plain().contains("Context compacted"));
    assert!(view.frame.plain().contains("test-runner"));
    view.input(Input::Key(ctrl_key('t')))?;
    assert!(!view.frame.plain().contains("Check ACP auth error code"));
    type_text(&mut view, "check oauth retry")?;
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    assert!(
        view.frame
            .plain()
            .contains("Steered live: check oauth retry")
    );
    view.input(Input::Key(Key::press(KeyCode::Escape)))?;
    assert!(view.frame.plain().contains("Stopped subagent"));

    view.input(Input::Key(Key::press(KeyCode::Function(9))))?;
    assert!(view.frame.plain().contains("Changes that will be reverted"));
    view.input(Input::Key(Key::press(KeyCode::Tab)))?;
    assert!(view.frame.plain().contains("● Files only"));
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    assert!(view.frame.plain().contains("Rewound (Files only)"));

    view.input(Input::Key(Key::press(KeyCode::Function(10))))?;
    assert!(view.frame.plain().contains("ACTIVE SESSIONS"));
    assert!(
        view.frame
            .plain()
            .contains("Handle expired ACP auth tokens")
    );
    view.input(Input::Key(ctrl_key('r')))?;
    assert!(view.frame.plain().contains("Reconnected session"));

    view.input(Input::Key(Key::press(KeyCode::Function(11))))?;
    assert!(view.frame.plain().contains("gleam test --watch"));
    view.input(Input::Key(Key::press(KeyCode::Char('k'))))?;
    assert!(view.frame.plain().contains("■ stopped"));
    view.input(Input::Key(Key::press(KeyCode::Char('c'))))?;
    assert!(view.frame.plain().contains("1 running"));

    view.input(Input::Key(Key::press(KeyCode::Function(12))))?;
    assert!(view.frame.plain().contains("Authentication required"));
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    assert!(view.frame.plain().contains("3/4 connected"));

    view.input(Input::Key(Key::press(KeyCode::Escape)))?;
    type_text(&mut view, "/status")?;
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    assert!(view.frame.plain().contains("ACTIVE PERMISSION RULES"));
    view.input(Input::Key(Key::press(KeyCode::Char('b'))))?;
    assert!(view.frame.plain().contains("$10.00"));
    view.input(Input::Key(Key::press(KeyCode::Char('x'))))?;
    assert!(!view.frame.plain().contains("./x fixtures"));

    view.unmount()?;
    Ok(())
}

#[test]
fn runtime_provider_effort_and_budget_cycling() {
    use crate::{
        palette_window_start,
        runtime_state::{Effort, Provider, RewindScope, RuntimeUiState},
    };

    assert_eq!(Provider::Claude.next(), Provider::Codex);
    assert_eq!(Provider::Codex.next(), Provider::Antigravity);
    assert_eq!(Provider::Antigravity.next(), Provider::Claude);
    assert_eq!(Provider::Claude.label(), "Claude");
    assert_eq!(Provider::Codex.label(), "Codex");
    assert_eq!(Provider::Antigravity.label(), "Antigravity");
    for prov in Provider::ALL {
        assert_eq!(prov.models().len(), 3);
        assert_eq!(prov.capabilities().len(), 4);
    }

    assert_eq!(Effort::Low.step(-1), Effort::Low);
    assert_eq!(Effort::Low.step(1), Effort::Medium);
    assert_eq!(Effort::Medium.step(1), Effort::High);
    assert_eq!(Effort::High.step(1), Effort::Max);
    assert_eq!(Effort::Max.step(1), Effort::Max);
    assert_eq!(Effort::Max.label(), "max");

    assert_eq!(RewindScope::FilesAndChat.next(), RewindScope::FilesOnly);
    assert_eq!(RewindScope::FilesOnly.next(), RewindScope::ChatOnly);
    assert_eq!(RewindScope::ChatOnly.next(), RewindScope::FilesAndChat);
    assert_eq!(RewindScope::ChatOnly.label(), "Conversation only");

    let mut state = RuntimeUiState::default();
    assert_eq!(state.active_model_id(), "claude-opus-4-6");
    state.cycle_budget();
    assert!((state.budget_cap_usd - 10.0).abs() < f64::EPSILON);
    state.cycle_budget();
    assert!((state.budget_cap_usd - 20.0).abs() < f64::EPSILON);
    state.cycle_budget();
    assert!((state.budget_cap_usd - 2.0).abs() < f64::EPSILON);
    state.cycle_budget();
    assert!((state.budget_cap_usd - 5.0).abs() < f64::EPSILON);

    assert_eq!(palette_window_start(0, 13, 5), 0);
    assert_eq!(palette_window_start(6, 13, 5), 4);
    assert_eq!(palette_window_start(12, 13, 5), 8);
    assert_eq!(palette_window_start(2, 3, 5), 0);
}

#[test]
fn runtime_model_question_network_and_rewind_keys() {
    use crate::runtime_state::{Effort, Provider, RewindScope, RuntimeUiState};

    let mut state = RuntimeUiState::default();
    state.handle_model_key(&Key::press(KeyCode::Char('2')));
    assert_eq!(state.active_model_id(), "claude-sonnet-4-6");
    state.handle_model_key(&Key::press(KeyCode::Up));
    assert_eq!(state.active_model_id(), "claude-opus-4-6");
    state.handle_model_key(&Key::press(KeyCode::Down));
    assert_eq!(state.active_model_id(), "claude-sonnet-4-6");
    state.handle_model_key(&Key::press(KeyCode::Left));
    assert_eq!(state.effort, Effort::Medium);
    state.handle_model_key(&Key::press(KeyCode::Char('b')));
    assert!((state.budget_cap_usd - 10.0).abs() < f64::EPSILON);
    state.handle_model_key(&Key::press(KeyCode::Tab));
    assert_eq!(state.provider, Provider::Codex);
    let msg = state
        .handle_model_key(&Key::press(KeyCode::Enter))
        .expect("apply model");
    assert!(msg.contains("gpt-5.3-codex"));

    state.handle_question_key(&Key::press(KeyCode::Down));
    state.handle_question_key(&Key::press(KeyCode::Char(' ')));
    assert!(!state.q1_checked[1]);
    state.handle_question_key(&Key::press(KeyCode::Right));
    assert_eq!(state.question_step, 1);
    state.handle_question_key(&Key::press(KeyCode::Down));
    state.handle_question_key(&Key::press(KeyCode::Char(' ')));
    assert_eq!(state.q2_choice, 1);
    state.handle_question_key(&Key::press(KeyCode::Left));
    assert_eq!(state.question_step, 0);
    assert!(
        state
            .handle_question_key(&Key::press(KeyCode::Enter))
            .is_none()
    );
    let done = state
        .handle_question_key(&Key::press(KeyCode::Enter))
        .expect("submit answers");
    assert!(done.contains("1 rewind options"));

    state.handle_network_key(&Key::press(KeyCode::Char('3')));
    let denied = state
        .handle_network_key(&Key::press(KeyCode::Enter))
        .expect("deny");
    assert!(denied.contains("Denied"));
    state.handle_network_key(&Key::press(KeyCode::Char('1')));
    state.handle_network_key(&Key::press(KeyCode::Char('e')));
    let allowed = state
        .handle_network_key(&Key::press(KeyCode::Enter))
        .expect("allow once");
    assert!(allowed.contains("write_to_repo: true"));

    state.handle_rewind_key(&Key::press(KeyCode::Char('4')));
    assert_eq!(state.rewind_selected, 3);
    state.handle_rewind_key(&Key::press(KeyCode::Up));
    assert_eq!(state.rewind_selected, 2);
    state.handle_rewind_key(&Key::press(KeyCode::Tab));
    assert_eq!(state.rewind_scope, RewindScope::FilesOnly);
    let rw = state
        .handle_rewind_key(&Key::press(KeyCode::Enter))
        .expect("rewind");
    assert!(rw.contains("3e09bc7"));
}

#[test]
fn runtime_resume_tasks_mcp_and_policy_keys() {
    use crate::runtime_state::{McpState, RuntimeUiState, TaskStatus};

    let mut state = RuntimeUiState::default();
    assert_eq!(state.filtered_saved_sessions().len(), 2);
    state.handle_resume_key(&Key::press(KeyCode::Char('z')));
    state.handle_resume_key(&Key::press(KeyCode::Char('z')));
    assert_eq!(state.filtered_saved_sessions().len(), 4);
    for _ in 0..6 {
        state.handle_resume_key(&Key::press(KeyCode::Backspace));
    }
    assert!(state.resume_query.is_empty());
    let fork = state
        .handle_resume_key(&ctrl_key('f'))
        .expect("fork session");
    assert!(fork.contains("Forked session"));
    let rec = state
        .handle_resume_key(&Key::press(KeyCode::Char('r')))
        .expect("reconnect");
    assert!(rec.contains("Reconnected"));
    let res = state
        .handle_resume_key(&Key::press(KeyCode::Enter))
        .expect("resume");
    assert!(res.contains("Resumed"));

    assert_eq!(state.running_task_count(), 2);
    state.handle_tasks_key(&Key::press(KeyCode::Down));
    assert_eq!(state.task_selected, 1);
    let stopped = state
        .handle_tasks_key(&Key::press(KeyCode::Char('k')))
        .expect("stop");
    assert!(stopped.contains("parity-audit"));
    assert_eq!(state.tasks[1].status, TaskStatus::Stopped);
    let cleared = state
        .handle_tasks_key(&Key::press(KeyCode::Char('c')))
        .expect("clear");
    assert!(cleared.contains("Cleared 3"));
    assert_eq!(state.tasks.len(), 1);

    assert_eq!(state.connected_mcp_count(), 2);
    state.handle_mcp_key(&Key::press(KeyCode::Char('r')));
    assert_eq!(state.mcp_servers[2].state, McpState::Connected);
    state.handle_mcp_key(&Key::press(KeyCode::Char(' ')));
    assert_eq!(state.mcp_servers[2].state, McpState::Disabled);
    state.handle_mcp_key(&Key::press(KeyCode::Char(' ')));
    assert_eq!(state.mcp_servers[2].state, McpState::Connected);
    state.handle_mcp_key(&Key::press(KeyCode::Char('3')));
    let dis = state
        .handle_mcp_key(&Key::press(KeyCode::Enter))
        .expect("disable via action");
    assert!(dis.contains("Disabled doop"));

    state.rule_selected = 0;
    let locked = state
        .handle_status_key(&Key::press(KeyCode::Char('x')))
        .expect("locked rule");
    assert!(locked.contains("Locked safety rule"));
    state.handle_status_key(&Key::press(KeyCode::Down));
    state.handle_status_key(&Key::press(KeyCode::Down));
    let revoked = state
        .handle_status_key(&Key::press(KeyCode::Char('x')))
        .expect("revoke");
    assert!(revoked.contains("./x fixtures"));
}

#[test]
fn runtime_slash_palette_and_wheel_navigation() -> io::Result<()> {
    let mut view = mount_view(136, 38)?;

    for (query, expected) in [
        ("/mo", "Model & Provider"),
        ("/as", "Which rewind options"),
        ("/ne", "api.github.com:443"),
        ("/rew", "Changes that will be reverted"),
        ("/res", "ACTIVE SESSIONS"),
        ("/ta", "gleam test --watch"),
        ("/mc", "MCP Servers"),
        ("/st", "ACTIVE PERMISSION RULES"),
        ("/su", "Context compacted"),
    ] {
        type_text(&mut view, query)?;
        view.input(Input::Key(Key::press(KeyCode::Enter)))?;
        let plain = view.frame.plain();
        assert!(
            plain.contains(expected),
            "expected {expected:?} after {query:?}:\n{plain}"
        );
        view.input(Input::Key(Key::press(KeyCode::Escape)))?;
        if query == "/su" {
            view.input(Input::Key(Key::press(KeyCode::Escape)))?;
        }
    }

    // Wheel scrolling moves selection across runtime screens.
    view.input(Input::Key(Key::press(KeyCode::Function(5))))?;
    view.input(Input::Mouse(Mouse::scroll_down(20, 20)))?;
    assert!(view.frame.plain().contains("❯ 2. Claude Sonnet 4.6"));
    view.input(Input::Mouse(Mouse::scroll_up(20, 20)))?;
    assert!(view.frame.plain().contains("❯ 1. Claude Opus 4.6"));

    view.input(Input::Key(Key::press(KeyCode::Function(9))))?;
    view.input(Input::Mouse(Mouse::scroll_down(20, 20)))?;
    assert!(view.frame.plain().contains("git snapshot 3e09bc7"));

    view.input(Input::Key(Key::press(KeyCode::Function(11))))?;
    view.input(Input::Mouse(Mouse::scroll_down(20, 20)))?;
    assert!(view.frame.plain().contains("Scanning ACP & Codex"));

    view.input(Input::Key(Key::press(KeyCode::Function(12))))?;
    view.input(Input::Mouse(Mouse::scroll_up(20, 20)))?;
    assert!(view.frame.plain().contains("linear · Connected"));

    // Subagent progress animates cleanly on animation ticks.
    view.input(Input::Key(Key::press(KeyCode::Function(8))))?;
    for step in 1..=80u64 {
        view.tick(Duration::from_millis(step * 45))?;
    }
    assert!(view.frame.plain().contains("51/51 passed"));

    // Follow-up prompt from /tasks transitions cleanly to Session.
    view.input(Input::Key(Key::press(KeyCode::Function(11))))?;
    type_text(&mut view, "run build status")?;
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    assert!(view.frame.plain().contains("run build status"));

    // Wheel scrolling on /status moves between permission rules.
    type_text(&mut view, "/status")?;
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    view.input(Input::Mouse(Mouse::scroll_down(20, 20)))?;
    assert!(
        view.frame
            .plain()
            .contains("❯ Allow   session    gleam test")
    );
    view.input(Input::Mouse(Mouse::scroll_up(20, 20)))?;
    assert!(
        view.frame
            .plain()
            .contains("❯ Allow   session    ./x fixtures")
    );

    view.unmount()?;
    Ok(())
}
