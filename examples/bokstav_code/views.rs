use crate::{
    ACCENT, ACCENT_TINT, ACTION, ACTION_TINT, BORDER, BORDER_STRONG, CODE_BG, CODE_CHROME, CODE_FG,
    CODE_LABEL, CYAN, DIFF_ADD_BG, DIFF_DEL_BG, DIM, GROUND, INK, OK, PANEL, SOFT, SUBTLE, SURFACE,
    SYNTAX_ATTR, SYNTAX_COMMENT, SYNTAX_CONST, SYNTAX_FN, SYNTAX_KW, SYNTAX_STR, SYNTAX_TYPE, WARN,
    WARN_BG,
    engine::{
        APPROVAL_CHOICES, CODE_PREVIEW_LINES, Mode, StreamBlock, code_block_key,
        preview_code_literal,
    },
};
use dioxus_ink::prelude::*;
use markdawn::{Highlighter, InkOptions, InkRenderer, InkTheme, Node, SourceSpan};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};

pub(crate) fn bokstav_markdown_theme() -> InkTheme {
    InkTheme {
        text_fg: Some(Cow::Borrowed(SOFT)),
        surface_bg: Some(Cow::Borrowed(GROUND)),
        headings: [
            Some(Cow::Borrowed(ACCENT)),
            Some(Cow::Borrowed(ACTION)),
            Some(Cow::Borrowed(CYAN)),
            Some(Cow::Borrowed(OK)),
            Some(Cow::Borrowed(SOFT)),
            Some(Cow::Borrowed(DIM)),
        ],
        inline_code_fg: Some(Cow::Borrowed(CYAN)),
        inline_code_bg: None,
        code_block_fg: Some(Cow::Borrowed(CODE_FG)),
        code_block_bg: Some(Cow::Borrowed(CODE_BG)),
        code_block_header_bg: Some(Cow::Borrowed(CODE_CHROME)),
        code_block_border: Some(Cow::Borrowed(BORDER_STRONG)),
        code_block_label: Some(Cow::Borrowed(CODE_LABEL)),
        syntax_keyword: Some(Cow::Borrowed(SYNTAX_KW)),
        syntax_function: Some(Cow::Borrowed(SYNTAX_FN)),
        syntax_type: Some(Cow::Borrowed(SYNTAX_TYPE)),
        syntax_string: Some(Cow::Borrowed(SYNTAX_STR)),
        syntax_comment: Some(Cow::Borrowed(SYNTAX_COMMENT)),
        syntax_constant: Some(Cow::Borrowed(SYNTAX_CONST)),
        syntax_attribute: Some(Cow::Borrowed(SYNTAX_ATTR)),
        syntax_escape: Some(Cow::Borrowed(SYNTAX_ATTR)),
        syntax_label: Some(Cow::Borrowed(SYNTAX_KW)),
        link_fg: Some(Cow::Borrowed(CYAN)),
        link_url: Some(Cow::Borrowed(SUBTLE)),
        blockquote_bar: Some(Cow::Borrowed(BORDER_STRONG)),
        blockquote_fg: Some(Cow::Borrowed(DIM)),
        mark_fg: Some(Cow::Borrowed(GROUND)),
        mark_bg: Some(Cow::Borrowed(WARN)),
        alert_note: Some(Cow::Borrowed(ACTION)),
        alert_tip: Some(Cow::Borrowed(OK)),
        alert_important: Some(Cow::Borrowed(SYNTAX_CONST)),
        alert_warning: Some(Cow::Borrowed(WARN)),
        alert_caution: Some(Cow::Borrowed(ACCENT)),
        table_border: Some(Cow::Borrowed(BORDER)),
        list_bullet: Some(Cow::Borrowed(CYAN)),
        task_checked: Some(Cow::Borrowed(OK)),
        task_unchecked: Some(Cow::Borrowed(SUBTLE)),
        thematic_break: Some(Cow::Borrowed(BORDER)),
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct CodeBlockTarget {
    pub(crate) toggle_ref: BoxRef,
    pub(crate) copy_ref: BoxRef,
    pub(crate) lang: Option<String>,
    pub(crate) source: String,
    pub(crate) total_lines: usize,
    pub(crate) collapsible: bool,
}

pub(crate) type CodeBlockRegistry = CopyValue<BTreeMap<String, CodeBlockTarget>>;

const SESSION_DIFF: &[(usize, &str, &str)] = &[
    (112, " ", "  pub fn on_key(&mut self, key: Key) -> Action {"),
    (
        113,
        "-",
        "      KeyCode::Escape if self.turn_active => self.abort_and_clear(),",
    ),
    (113, "+", "      KeyCode::Escape if self.turn_active => {"),
    (
        114,
        "+",
        "          self.transport.send_cancel(self.active_turn_id);",
    ),
    (
        115,
        "+",
        "          Action::PreserveDraft(self.composer.draft_snapshot())",
    ),
    (116, "+", "      }"),
];

const GLEAM_DIFF: &[(usize, &str, &str)] = &[
    (84, " ", "  pub type ClientFrame {"),
    (
        85,
        "+",
        "    CancelTurn(turn_id: String, preserve_draft: Bool)",
    ),
    (
        86,
        " ",
        "    SubmitPrompt(session_id: String, text: String)",
    ),
    (87, " ", "  }"),
];

const PLAN_ROWS: &[(&str, &str, &str, &str, &str, bool)] = &[
    (
        "✓",
        "client.tui.shell",
        "Alternate screen & inline scrollback lifecycle",
        "tui.shell",
        "done",
        false,
    ),
    (
        "✓",
        "client.tui.markdown",
        "Native dioxus-ink markdawn streaming renderer",
        "tui.md",
        "done",
        false,
    ),
    (
        "●",
        "client.tui.composer",
        "Live composer, Esc cancel & draft queue",
        "tui.cancel",
        "doing",
        true,
    ),
    (
        "○",
        "client.tui.diff",
        "Unified syntax-highlighted Rust diff blocks",
        "tui.diff",
        "ready",
        false,
    ),
    (
        "◌",
        "client.tui.workers",
        "Parallel nrun worker switcher & log tail",
        "tui.work",
        "blocked",
        false,
    ),
];

const SHORTCUT_ROWS: &[(&str, &str, &str, &str)] = &[
    ("Shift+Tab ", "cycle mode     ", "^O   ", "toggle diffs"),
    ("Enter     ", "send / queue   ", "Esc  ", "cancel stream"),
    ("PgUp/PgDn ", "scroll chat    ", "/    ", "slash palette"),
    ("F1-4      ", "switch screen  ", "^C   ", "quit (^Q)"),
];

#[component]
fn Chip(label: &'static str, fg: &'static str, bg: &'static str) -> Element {
    rsx! {
        row { flex_shrink: 0,
            text { color: fg, background_color: bg, " {label} " }
        }
    }
}

#[component]
fn Rule(width: usize, color: &'static str) -> Element {
    let line = "─".repeat(width.max(1));
    rsx! {
        text { color: color, wrap: "truncate-end", "{line}" }
    }
}

#[component]
pub(crate) fn TopBar(
    project: &'static str,
    branch: &'static str,
    claim: &'static str,
    nav_refs: [BoxRef; 3],
) -> Element {
    let [home_ref, branch_ref, claim_ref] = nav_refs;
    rsx! {
        row { width: "100%", flex_shrink: 0, background_color: SURFACE, padding_x: 1,
            row { box_ref: home_ref,
                text { color: ACCENT, bold: true, "bokstav" }
                text { color: SUBTLE, " / " }
                text { color: SOFT, "{project}" }
            }
            spacer {}
            text { color: OK, "● macbook-pro · nrun" }
            text { color: SUBTLE, " │ " }
            row { box_ref: branch_ref, text { color: CYAN, "{branch}" } }
            text { color: SUBTLE, " │ " }
            row { box_ref: claim_ref, text { color: ACTION, "{claim}" } }
        }
    }
}

#[component]
fn PromptTurn(message: String, time: &'static str, dimmed: bool) -> Element {
    let fg = if dimmed { DIM } else { INK };
    let caret = if dimmed { SUBTLE } else { ACCENT };
    rsx! {
        row { width: "100%", flex_shrink: 0, background_color: PANEL, padding_x: 1,
            text { color: caret, bold: true, "❯ " }
            row { flex_grow: 1, flex_shrink: 1,
                text { color: fg, bold: !dimmed, "{message}" }
            }
            text { color: SUBTLE, " {time}" }
        }
    }
}

#[component]
fn ToolHead(
    dot_color: &'static str,
    name: &'static str,
    target: &'static str,
    meta: &'static str,
    dimmed: bool,
) -> Element {
    let name_color = if dimmed { DIM } else { INK };
    let target_color = if dimmed { SUBTLE } else { CYAN };
    let dot = if dimmed { SUBTLE } else { dot_color };
    rsx! {
        row { width: "100%", flex_shrink: 0,
            text { color: dot, bold: true, "● " }
            text { color: name_color, bold: !dimmed, "{name} " }
            text { color: target_color, "{target}" }
            spacer {}
            text { color: SUBTLE, "{meta}" }
        }
    }
}

#[component]
fn DiffBlock(lines: &'static [(usize, &'static str, &'static str)], dimmed: bool) -> Element {
    rsx! {
        column { padding_left: 4, flex_shrink: 0,
            for (idx, &(num, sign, code)) in lines.iter().enumerate() {
                {
                    let (bg, fg) = match (sign, dimmed) {
                        ("+", false) => (Some(DIFF_ADD_BG), OK),
                        ("+", true) => (Some(DIFF_ADD_BG), DIM),
                        ("-", false) => (Some(DIFF_DEL_BG), ACCENT),
                        ("-", true) => (Some(DIFF_DEL_BG), DIM),
                        _ => (None, if dimmed { SUBTLE } else { DIM }),
                    };
                    let formatted = format!("{num:>4} {sign} {code}");
                    rsx! {
                        row { key: "{idx}", width: "100%", background_color: bg,
                            text { color: fg, wrap: "truncate-end", "{formatted}" }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(crate) fn ChoiceLine(
    selected: bool,
    key_label: &'static str,
    key_width: usize,
    label: &'static str,
    hint: &'static str,
    cmd_style: bool,
    row_ref: BoxRef,
) -> Element {
    let bg = selected.then_some(PANEL);
    let key_color = if selected {
        ACCENT
    } else if cmd_style {
        ACTION
    } else {
        DIM
    };
    let label_color = if selected { INK } else { SOFT };
    let caret = if selected { "❯ " } else { "  " };
    let padded_key = format!("{key_label:<key_width$}");
    rsx! {
        row { box_ref: row_ref, width: "100%", background_color: bg, padding_x: 1,
            text { color: ACCENT, bold: true, "{caret}" }
            text { color: key_color, bold: true, "{padded_key}" }
            text { color: label_color, bold: selected, " {label}" }
            spacer {}
            text { color: SUBTLE, "{hint}" }
        }
    }
}

#[component]
pub(crate) fn Composer(
    width: usize,
    before: String,
    cursor_ch: String,
    after: String,
    empty: bool,
    placeholder: &'static str,
    hint: String,
    input_ref: BoxRef,
) -> Element {
    rsx! {
        column { width: "100%", flex_shrink: 0,
            Rule { width, color: BORDER_STRONG }
            row { box_ref: input_ref, width: "100%", padding_x: 1,
                text { color: ACCENT, bold: true, "❯ " }
                if empty {
                    text { color: GROUND, background_color: ACCENT, " " }
                    text { color: SUBTLE, "{placeholder}" }
                } else {
                    text { color: INK, "{before}" }
                    text { color: GROUND, background_color: ACCENT, "{cursor_ch}" }
                    text { color: INK, "{after}" }
                }
                spacer {}
                text { color: SUBTLE, wrap: "truncate-end", "{hint}" }
            }
            Rule { width, color: BORDER_STRONG }
        }
    }
}

#[component]
pub(crate) fn FooterBar(
    mode: Mode,
    model: &'static str,
    context: String,
    hints: &'static str,
    mode_ref: BoxRef,
) -> Element {
    let (label, fg, bg) = mode.badge();
    rsx! {
        row { width: "100%", flex_shrink: 0, padding_x: 1, gap: 2,
            row { box_ref: mode_ref, flex_shrink: 0,
                Chip { label, fg, bg }
            }
            row { flex_shrink: 0,
                text { color: SOFT, " {model} · markdawn" }
                text { color: SUBTLE, " · " }
                text { color: DIM, "{context}" }
            }
            spacer {}
            text { color: SUBTLE, wrap: "truncate-end", "{hints}" }
        }
    }
}

#[component]
fn WelcomeBox(cols: usize) -> Element {
    let inner = cols.saturating_sub(4);
    let title = " Bokstav Code v0.4.0 ";
    let dashes = inner.saturating_sub(2 + 3 + title.len());
    let top_fill = "─".repeat(dashes);
    let left_w = ((inner.saturating_sub(4)) * 46 / 100).max(58);
    let right_inner = inner.saturating_sub(left_w + 5);
    let divider = "─".repeat(right_inner.max(8));

    rsx! {
        column { width: "100%",
            row { width: "100%",
                text { color: BORDER_STRONG, "╭───" }
                text { color: ACCENT, bold: true, " Bokstav Code" }
                text { color: DIM, " v0.4.0 " }
                text { color: BORDER_STRONG, "{top_fill}╮" }
            }
            row {
                width: "100%",
                border_style: "round",
                border_top: false,
                border_bottom: true,
                border_left: true,
                border_right: true,
                border_color: BORDER_STRONG,
                border_background_color: GROUND,
                column { width: left_w, padding_x: 1, padding_y: 1, gap: 1,
                    row { gap: 2,
                        column {
                            text { color: ACCENT, bold: true, " ▛▀▀▖" }
                            text { color: ACCENT, bold: true, " ▛▀▀▚" }
                            text { color: ACCENT, bold: true, " ▀▀▀▘" }
                        }
                        column {
                            text { color: INK, bold: true, "Welcome back, Brendan" }
                            text { color: DIM, "claude-opus-4-6 · streaming markdawn via dioxus-ink" }
                            text { color: CYAN, "~/git/necessary/bokstav" }
                        }
                    }
                    row { gap: 1,
                        Chip { label: "nrun connected", fg: OK, bg: DIFF_ADD_BG }
                        Chip { label: "spec 67/67", fg: ACTION, bg: ACTION_TINT }
                        Chip { label: "2 worktrees", fg: SOFT, bg: PANEL }
                        Chip { label: "1 question", fg: ACCENT, bg: ACCENT_TINT }
                    }
                }
                column {
                    flex_grow: 1,
                    border_style: "single",
                    border_top: false,
                    border_bottom: false,
                    border_right: false,
                    border_left: true,
                    border_color: BORDER_STRONG,
                    border_background_color: GROUND,
                    padding_x: 1,
                    row {
                        text { color: ACCENT, bold: true, "Ready in nplan" }
                        spacer {}
                        text { color: SUBTLE, "/plan" }
                    }
                    row {
                        text { color: ACTION, "client.tui.composer " }
                        text { color: INK, "Live prompt, Esc cancel & queue" }
                        spacer {}
                        text { color: OK, "P0" }
                    }
                    row {
                        text { color: DIM, "client.tui.diff     " }
                        text { color: SOFT, "Unified Rust diff view" }
                        spacer {}
                        text { color: DIM, "P1" }
                    }
                    row {
                        text { color: DIM, "daemon.relay.ping   " }
                        text { color: SOFT, "WebTransport keepalive backoff" }
                        spacer {}
                        text { color: DIM, "P1" }
                    }
                    text { color: BORDER_STRONG, wrap: "truncate-end", "{divider}" }
                    row {
                        text { color: DIM, bold: true, "Recent activity" }
                        spacer {}
                        text { color: SUBTLE, "F2 session" }
                    }
                    row {
                        text { color: SOFT, "Wired incremental markdawn streaming blocks" }
                        spacer {}
                        text { color: SUBTLE, "just now" }
                    }
                }
            }
        }
    }
}

#[component]
pub(crate) fn WelcomeView(cols: usize, rows: usize, spin_idx: u64) -> Element {
    let spinner = ["◐", "◓", "◑", "◒"][(spin_idx as usize) % 4];
    rsx! {
        column { flex_grow: 1, padding_x: 2, padding_top: 1,
            WelcomeBox { cols }
            row { width: "100%", padding_x: 1, gap: 3, margin_top: 1,
                column { flex_grow: 1,
                    text { color: DIM, bold: true, "Try interactive streaming" }
                    row {
                        text { color: ACCENT, "› " }
                        text { color: SOFT, "Type any prompt below + " }
                        text { color: INK, bold: true, "Enter" }
                        text { color: SOFT, " to stream live " }
                        text { color: CYAN, "markdawn" }
                        text { color: SOFT, " blocks" }
                    }
                    row {
                        text { color: ACCENT, "› " }
                        text { color: SOFT, "Run " }
                        text { color: ACTION, "/demo" }
                        text { color: SOFT, " for a streaming table, task list, code block & alert" }
                    }
                    row {
                        text { color: ACCENT, "› " }
                        text { color: SOFT, "Type while streaming + " }
                        text { color: INK, bold: true, "Enter" }
                        text { color: SOFT, " to queue, or " }
                        text { color: INK, bold: true, "Esc" }
                        text { color: SOFT, " to cancel & keep draft" }
                    }
                    row {
                        text { color: ACCENT, "› " }
                        text { color: SOFT, "Press " }
                        text { color: INK, bold: true, "F1–F4" }
                        text { color: SUBTLE, " (or Alt+1–4) to jump screens, or mention " }
                        text { color: WARN, "fixture" }
                    }
                }
                column { width: 53,
                    text { color: DIM, bold: true, "Shortcuts" }
                    for (idx, &(k1, d1, k2, d2)) in SHORTCUT_ROWS.iter().enumerate() {
                        row { key: "{idx}",
                            text { color: INK, bold: true, "{k1}" }
                            text { color: SOFT, "{d1}" }
                            text { color: INK, bold: true, "{k2}" }
                            text { color: SOFT, "{d2}" }
                        }
                    }
                }
            }
            column { padding_x: 1, margin_top: 1,
                text { color: DIM, bold: true, "Live on macbook-pro" }
                row {
                    text { color: WARN, bold: true, "{spinner} " }
                    text { color: CYAN, "nrun/wire-fixtures " }
                    text { color: SOFT, "running " }
                    text { color: INK, "./x fixtures " }
                    text { color: SUBTLE, "(worktree · 00:19)" }
                    spacer {}
                    text { color: SUBTLE, "F3 approve" }
                }
                row {
                    text { color: OK, bold: true, "● " }
                    text { color: CYAN, "nrun/markdawn-ink " }
                    text { color: SOFT, "ready — streaming RSX adapter active" }
                    spacer {}
                    text { color: SUBTLE, "/demo" }
                }
            }
            spacer {}
            row { width: "100%", padding_x: 1,
                text { color: SUBTLE, "nrun daemon healthy · 2 active worktrees · markdawn streaming ready" }
                spacer {}
                text { color: SUBTLE, "Iosevka · {cols}×{rows}" }
            }
        }
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct TurnSnapshot {
    pub(crate) prompt: String,
    pub(crate) time: &'static str,
    pub(crate) show_sample_tools: bool,
    pub(crate) blocks: Vec<StreamBlock>,
    pub(crate) streaming: bool,
}

#[component]
fn CollapsibleCodeBlock(
    block_key: String,
    info: Option<String>,
    literal: String,
    source_span: SourceSpan,
    expanded: bool,
    mut registry: CodeBlockRegistry,
) -> Element {
    let toggle_ref = use_box_ref();
    let copy_ref = use_box_ref();
    let lang = info
        .as_deref()
        .and_then(|s| s.split_whitespace().next())
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let (preview, total_lines, hidden_lines) = preview_code_literal(&literal, CODE_PREVIEW_LINES);
    let collapsible = hidden_lines > 0;
    let source = literal.strip_suffix('\n').unwrap_or(&literal).to_owned();

    registry.write().insert(
        block_key.clone(),
        CodeBlockTarget {
            toggle_ref,
            copy_ref,
            lang,
            source: source.clone(),
            total_lines,
            collapsible,
        },
    );
    let cleanup_key = block_key;
    use_drop(move || {
        if let Ok(mut reg) = registry.try_write() {
            reg.remove(&cleanup_key);
        }
    });

    let displayed = if expanded || !collapsible {
        source
    } else {
        preview
    };
    let node = Node::<()>::CodeBlock {
        info,
        literal: displayed,
        source: source_span,
    };
    let graphics = use_graphics_protocol() != GraphicsProtocol::None;
    let cell_px = use_cell_size();
    let mut renderer = InkRenderer::default()
        .with_options(InkOptions::all())
        .with_theme(bokstav_markdown_theme())
        .with_graphics(graphics, cell_px);
    if let Ok(highlighter) = Highlighter::new() {
        renderer = renderer.with_highlighter(highlighter);
    }

    let toggle_label = if expanded {
        format!("▾ Collapse ({total_lines} lines)")
    } else {
        format!("▸ Show all {total_lines} lines (+{hidden_lines} more)")
    };

    rsx! {
        column { width: "100%", flex_shrink: 0,
            {renderer.render_node(&node)}
            row {
                width: "100%",
                flex_shrink: 0,
                border_style: "single",
                border_top: false,
                border_right: false,
                border_bottom: false,
                border_left: true,
                border_color: BORDER_STRONG,
                border_background_color: CODE_CHROME,
                background_color: CODE_CHROME,
                padding_x: 1,
                if collapsible {
                    row { box_ref: toggle_ref, flex_shrink: 0,
                        text { color: SYNTAX_FN, "{toggle_label}" }
                    }
                    text { color: SUBTLE, "  ·  " }
                }
                row { box_ref: copy_ref, flex_shrink: 0,
                    text { color: CODE_LABEL, "copy" }
                }
                if collapsible {
                    spacer {}
                    text { color: SUBTLE, "^E all" }
                }
            }
        }
    }
}

#[component]
fn StreamingMarkdown(
    turn_idx: usize,
    blocks: Vec<StreamBlock>,
    streaming: bool,
    expanded_code_blocks: BTreeSet<String>,
    code_blocks: CodeBlockRegistry,
) -> Element {
    let graphics = use_graphics_protocol() != GraphicsProtocol::None;
    let cell_px = use_cell_size();
    let mut renderer = InkRenderer::default()
        .with_options(InkOptions::all())
        .with_theme(bokstav_markdown_theme())
        .with_graphics(graphics, cell_px);
    if let Ok(highlighter) = Highlighter::new() {
        renderer = renderer.with_highlighter(highlighter);
    }
    rsx! {
        column { padding_left: 2, gap: 1, flex_shrink: 0,
            for block in blocks.iter() {
                if let Node::CodeBlock { info, literal, source } = &block.node {
                    {
                        let block_key = code_block_key(turn_idx, block.id);
                        let expanded = expanded_code_blocks.contains(&block_key);
                        rsx! {
                            CollapsibleCodeBlock {
                                key: "{block.id}",
                                block_key,
                                info: info.clone(),
                                literal: literal.clone(),
                                source_span: *source,
                                expanded,
                                registry: code_blocks,
                            }
                        }
                    }
                } else {
                    column { key: "{block.id}",
                        {renderer.render_node(&block.node)}
                    }
                }
            }
            if streaming {
                text { color: ACCENT, bold: true, "▊" }
            }
        }
    }
}

#[component]
pub(crate) fn SessionView(
    turns: Vec<TurnSnapshot>,
    expanded_tools: bool,
    expanded_code_blocks: BTreeSet<String>,
    code_blocks: CodeBlockRegistry,
    streaming: bool,
    cancelled: bool,
    block_count: usize,
    provisional_blocks: usize,
    tokens: usize,
    queued_count: usize,
    scroll_y: usize,
    max_scroll: usize,
    auto_follow: bool,
    spin_idx: u64,
    toast: Option<String>,
    viewport_ref: BoxRef,
    content_ref: BoxRef,
    tools_toggle_ref: BoxRef,
    bottom_ref: BoxRef,
) -> Element {
    let spinner = ["✶", "✸", "✹", "✺", "✹", "✷"][(spin_idx as usize) % 6];
    let queue_label = match queued_count {
        0 => String::new(),
        1 => " · 1 queued".to_owned(),
        n => format!(" · {n} queued"),
    };
    let scroll_label = if max_scroll == 0 {
        if queued_count == 0 {
            "wheel / PgUp scroll".to_owned()
        } else {
            format!("{queued_count} queued")
        }
    } else if auto_follow {
        format!("scroll {max_scroll}/{max_scroll}{queue_label}")
    } else {
        format!("↑ scroll {scroll_y}/{max_scroll} · ↓ bottom{queue_label}")
    };

    rsx! {
        column { flex_grow: 1, flex_shrink: 1, padding_x: 1, padding_top: 1, overflow_y: "hidden",
            column {
                box_ref: viewport_ref,
                flex_grow: 1,
                flex_shrink: 1,
                overflow_y: "hidden",
                content_offset_y: scroll_y,
                column { box_ref: content_ref, width: "100%", flex_shrink: 0, gap: 1,
                    for (idx, turn) in turns.into_iter().enumerate() {
                        column { key: "{idx}", width: "100%", flex_shrink: 0,
                            PromptTurn { message: turn.prompt, time: turn.time, dimmed: false }
                            if turn.show_sample_tools {
                                row { box_ref: tools_toggle_ref, padding_x: 1, margin_top: 1, flex_shrink: 0,
                                    text { color: WARN, "✦ " }
                                    text { color: SUBTLE, italic: true, "Thought for 2.4s — checked SessionHandle::on_key and ComposerState draft queue" }
                                    spacer {}
                                    text { color: SUBTLE, "^O toggle details" }
                                }
                                if expanded_tools {
                                    column { padding_x: 1, flex_shrink: 0,
                                        ToolHead { dot_color: OK, name: "Update", target: "crates/bokstav-client/src/session.rs", meta: "+5 -1 · 31ms", dimmed: false }
                                        DiffBlock { lines: SESSION_DIFF, dimmed: false }
                                        ToolHead { dot_color: OK, name: "Bash", target: "./x test --filter cancel_turn", meta: "exit 0 · 2/2 passed", dimmed: false }
                                    }
                                } else {
                                    row { padding_x: 1, flex_shrink: 0,
                                        text { color: OK, "● " }
                                        text { color: DIM, "2 tool calls collapsed (Update session.rs +5 -1 · Bash 2/2 passed)" }
                                    }
                                }
                            }
                            column { padding_x: 1, margin_top: 1, flex_shrink: 0,
                                StreamingMarkdown {
                                    turn_idx: idx,
                                    blocks: turn.blocks,
                                    streaming: turn.streaming,
                                    expanded_code_blocks: expanded_code_blocks.clone(),
                                    code_blocks,
                                }
                            }
                        }
                    }
                }
            }
            row { width: "100%", padding_x: 1, flex_shrink: 0,
                if let Some(msg) = toast {
                    text { color: ACCENT, bold: true, "● " }
                    text { color: SOFT, "{msg}" }
                } else if streaming {
                    text { color: WARN, bold: true, "{spinner} " }
                    text { color: WARN, "Streaming markdawn… " }
                    text { color: SUBTLE, "(esc to interrupt · {block_count} blocks · {provisional_blocks} provisional · ↓ {tokens} tok)" }
                } else if cancelled {
                    text { color: ACCENT, bold: true, "● " }
                    text { color: DIM, "Stream cancelled · partial markdawn settled" }
                } else {
                    text { color: OK, bold: true, "● " }
                    text { color: DIM, "Done · {block_count} markdawn blocks committed (↓ {tokens} tok)" }
                }
                spacer {}
                row { box_ref: bottom_ref, flex_shrink: 0,
                    text { color: if !auto_follow && max_scroll > 0 { ACTION } else if queued_count > 0 { ACTION } else { SUBTLE }, "{scroll_label}" }
                }
            }
        }
    }
}

#[component]
pub(crate) fn ApprovalView(
    cols: usize,
    cmd: String,
    selected: usize,
    decision: Option<String>,
    choice_refs: [BoxRef; 3],
) -> Element {
    let rule_w = cols.saturating_sub(2);
    rsx! {
        column { flex_grow: 1, padding_x: 1, padding_top: 1,
            PromptTurn {
                message: "Regenerate the Gleam wire fixtures and verify Rust protocol compatibility before committing.".to_owned(),
                time: "20:44",
                dimmed: true,
            }
            column { padding_x: 1, margin_top: 1,
                ToolHead { dot_color: OK, name: "Read", target: "protocol/fixtures/wire.pc", meta: "3.4 KB · 9ms", dimmed: true }
                row { padding_left: 2,
                    text { color: SUBTLE, "└ Read binary vector header · schema v14 (CancelTurn frame missing)" }
                }
                ToolHead { dot_color: OK, name: "Update", target: "nrun/src/nrun/wire.gleam", meta: "+5 -0 · 22ms", dimmed: true }
                DiffBlock { lines: GLEAM_DIFF, dimmed: true }
                ToolHead { dot_color: ACCENT, name: "Bash", target: "./x fixtures && ./x integration", meta: "awaiting approval", dimmed: true }
                row { padding_left: 2,
                    text { color: SUBTLE, "└ Waiting for confirmation on macbook-pro…" }
                }
            }
            spacer {}
            column { width: "100%", flex_shrink: 0,
                Rule { width: rule_w, color: WARN }
                row { width: "100%", padding_x: 1,
                    text { color: WARN, bold: true, "Bash command" }
                    text { color: SUBTLE, " · " }
                    text { color: DIM, "macbook-pro" }
                    spacer {}
                    Chip { label: "writes repo files", fg: WARN, bg: WARN_BG }
                    text { " " }
                    Chip { label: "worktree: feat/tui-composer", fg: ACTION, bg: ACTION_TINT }
                }
                row { padding_left: 3, margin_top: 1,
                    text { color: CYAN, bold: true, "{cmd}" }
                }
                row { padding_left: 3,
                    text { color: DIM, "Regenerate protocol/fixtures/wire.pc from Gleam daemon and run Rust SDK integration tests" }
                }
                row { padding_x: 1, margin_top: 1,
                    text { color: INK, "Do you want to proceed?" }
                    if let Some(status) = decision {
                        spacer {}
                        text { color: OK, "{status}" }
                    }
                }
                for (index, &(key_label, label, hint)) in APPROVAL_CHOICES.iter().enumerate() {
                    ChoiceLine {
                        key: "{index}",
                        selected: index == selected,
                        key_label,
                        key_width: 2,
                        label,
                        hint,
                        cmd_style: false,
                        row_ref: choice_refs[index],
                    }
                }
                row { width: "100%", padding_x: 1, margin_top: 1,
                    text { color: SUBTLE, "↑/↓ to select · Enter to confirm & run · 1/2/3 choose · Esc to cancel" }
                    spacer {}
                    text { color: SUBTLE, "supervised by nrun" }
                }
                Rule { width: rule_w, color: BORDER }
            }
        }
    }
}

#[component]
pub(crate) fn PaletteView(cols: usize) -> Element {
    let rule_w = cols.saturating_sub(2);
    rsx! {
        column { flex_grow: 1, padding_x: 1, padding_top: 1,
            row { width: "100%", padding_x: 1,
                text { color: ACTION, bold: true, "◈ nplan" }
                text { color: DIM, " client.tui" }
                text { color: SUBTLE, " · 3/5 done · 0 stale" }
                spacer {}
                Chip { label: "3/5 done", fg: OK, bg: DIFF_ADD_BG }
                text { " " }
                Chip { label: "spec 67/67 shaped", fg: ACTION, bg: ACTION_TINT }
            }
            Rule { width: rule_w, color: BORDER }
            row { width: "100%", padding_x: 1,
                text { color: SUBTLE, "  NODE                  TITLE" }
                spacer {}
                text { color: SUBTLE, "RULE        STATUS" }
            }
            for (idx, &(mark, id, title, rule, state, active)) in PLAN_ROWS.iter().enumerate() {
                {
                    let state_color = match state {
                        "done" => OK,
                        "doing" => ACCENT,
                        "ready" => ACTION,
                        _ => SUBTLE,
                    };
                    let id_color = match state {
                        "doing" => INK,
                        "ready" => CYAN,
                        "done" => DIM,
                        _ => SUBTLE,
                    };
                    let title_color = match state {
                        "doing" => INK,
                        "ready" => SOFT,
                        _ => SUBTLE,
                    };
                    let id_col = format!("{id:<22}");
                    let rule_col = format!("{rule:<12}");
                    let state_col = format!("{state:>6}");
                    rsx! {
                        row {
                            key: "{idx}",
                            width: "100%",
                            background_color: active.then_some(PANEL),
                            padding_x: 1,
                            text { color: state_color, bold: active || state == "done", "{mark} " }
                            text { color: id_color, bold: active, "{id_col}" }
                            text { color: title_color, "{title}" }
                            spacer {}
                            text { color: if active { CYAN } else { SUBTLE }, "{rule_col}" }
                            text { color: state_color, bold: active, "{state_col}" }
                        }
                    }
                }
            }
            Rule { width: rule_w, color: BORDER }
            column { padding_x: 1, margin_top: 1,
                row { width: "100%",
                    text { color: OK, bold: true, "● " }
                    text { color: INK, bold: true, "Ship " }
                    text { color: CYAN, "5800117 " }
                    text { color: DIM, "feat: Add native dioxus-ink terminal RSX adapter" }
                    spacer {}
                    text { color: SUBTLE, "20:45" }
                }
                row { padding_left: 2,
                    text { color: DIM, "└ Select " }
                    text { color: ACTION, "/demo" }
                    text { color: DIM, " below to stream live markdawn blocks, or type to filter commands" }
                }
            }
            spacer {}
        }
    }
}
