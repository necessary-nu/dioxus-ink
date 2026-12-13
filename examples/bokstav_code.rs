use dioxus_ink::{prelude::*, runtime::run_with_options};
use std::{
    io::{self, IsTerminal},
    time::Duration,
};

const GROUND: &str = "#14162c";
const SURFACE: &str = "#1a1c39";
const PANEL: &str = "#232546";
const BORDER: &str = "#30335c";
const BORDER_STRONG: &str = "#484d82";
const INK: &str = "#f1f2f8";
const SOFT: &str = "#c9cce8";
const DIM: &str = "#9499c2";
const SUBTLE: &str = "#696d8a";
const ACCENT: &str = "#ff939c";
const ACCENT_TINT: &str = "#2d1d34";
const ACTION: &str = "#8e96ff";
const ACTION_TINT: &str = "#212550";
const OK: &str = "#8fd8b1";
const DIFF_ADD_BG: &str = "#172f31";
const DIFF_DEL_BG: &str = "#311c30";
const WARN: &str = "#f0c77a";
const WARN_BG: &str = "#2c2635";
const CYAN: &str = "#7bd5e8";
const SYNTAX_KW: &str = "#d49eff";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Welcome,
    Session,
    Approval,
    Palette,
}

impl Screen {
    fn from_arg(arg: &str) -> Option<Self> {
        match arg {
            "1" | "welcome" => Some(Self::Welcome),
            "2" | "session" => Some(Self::Session),
            "3" | "approval" => Some(Self::Approval),
            "4" | "palette" => Some(Self::Palette),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Plan,
    AcceptEdits,
    Approval,
}

impl Mode {
    fn next(self) -> Self {
        match self {
            Self::Plan => Self::AcceptEdits,
            Self::AcceptEdits => Self::Approval,
            Self::Approval => Self::Plan,
        }
    }

    fn badge(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Plan => ("▸ plan mode", ACTION, ACTION_TINT),
            Self::AcceptEdits => ("▸▸ accept edits", OK, DIFF_ADD_BG),
            Self::Approval => ("▲ approval", WARN, WARN_BG),
        }
    }
}

#[derive(Clone, Copy)]
struct SlashCommand {
    cmd: &'static str,
    desc: &'static str,
    hint: &'static str,
}

const COMMANDS: &[SlashCommand] = &[
    SlashCommand {
        cmd: "/plan",
        desc: "Show nplan work breakdown, ready frontier, and spec coverage",
        hint: "nplan",
    },
    SlashCommand {
        cmd: "/plan-next",
        desc: "Claim the highest-priority ready node in a fresh worktree",
        hint: "P0 ready",
    },
    SlashCommand {
        cmd: "/diff",
        desc: "Inspect staged & unstaged git diffs across worktrees",
        hint: "git",
    },
    SlashCommand {
        cmd: "/harness",
        desc: "Switch active agent harness (Claude · Codex · Native)",
        hint: "nrun",
    },
    SlashCommand {
        cmd: "/workers",
        desc: "Attach to background nrun worktree workers and tail logs",
        hint: "2 active",
    },
    SlashCommand {
        cmd: "/ship",
        desc: "Rebase, run nplan checks, and fast-forward main",
        hint: "delivery",
    },
    SlashCommand {
        cmd: "/compact",
        desc: "Summarize conversation history to free context window",
        hint: "23% used",
    },
    SlashCommand {
        cmd: "/clear",
        desc: "Clear transcript and start a fresh turn on current claim",
        hint: "session",
    },
];

const APPROVAL_CHOICES: &[(&str, &str, &str)] = &[
    ("1.", "Yes", "Enter"),
    (
        "2.",
        "Yes, and don't ask again for ./x fixtures / ./x integration in bokstav",
        "nrun policy",
    ),
    ("3.", "No, and tell Bokstav what to do differently", "Esc"),
];

const SESSION_DIFF: &[(usize, &str, &str)] = &[
    (
        112,
        " ",
        "    pub fn on_key(&mut self, key: Key) -> Action {",
    ),
    (
        113,
        "-",
        "        KeyCode::Escape if self.turn_active => self.abort_and_clear(),",
    ),
    (113, "+", "        KeyCode::Escape if self.turn_active => {"),
    (
        114,
        "+",
        "            self.transport.send_cancel(self.active_turn_id);",
    ),
    (115, "+", "            self.turn_active = false;"),
    (
        116,
        "+",
        "            Action::PreserveDraft(self.composer.draft_snapshot())",
    ),
    (117, "+", "        }"),
    (118, " ", "        _ => self.composer.handle(key),"),
];

const COMPOSER_DIFF: &[(usize, &str, &str)] = &[
    (
        64,
        " ",
        "    pub fn restore_draft(&mut self, draft: Draft) {",
    ),
    (65, "-", "        self.buffer.clear();"),
    (65, "+", "        self.buffer = draft.text;"),
    (
        66,
        "+",
        "        self.cursor = draft.cursor.min(self.buffer.len());",
    ),
    (67, "+", "        self.queued.retain(|q| !q.is_empty());"),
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
        "Native dioxus-ink markdawn renderer",
        "tui.md",
        "done",
        false,
    ),
    (
        "●",
        "client.tui.composer",
        "Multi-line prompt, Esc cancel & draft queue",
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
    ("Shift+Tab ", "cycle mode     ", "^P   ", "nplan frontier"),
    ("^O        ", "expand tools   ", "^W   ", "attach worker"),
    ("^G        ", "open $EDITOR   ", "Esc  ", "interrupt turn"),
    ("/         ", "commands       ", "F1-4 ", "switch screen"),
];

fn initial_screen() -> Screen {
    std::env::args()
        .nth(1)
        .as_deref()
        .and_then(Screen::from_arg)
        .unwrap_or(Screen::Welcome)
}

fn filtered_commands(query: &str) -> Vec<SlashCommand> {
    let needle = query.trim_start_matches('/');
    let matches: Vec<_> = COMMANDS
        .iter()
        .copied()
        .filter(|entry| needle.is_empty() || entry.cmd[1..].contains(needle))
        .collect();
    if matches.is_empty() {
        COMMANDS.to_vec()
    } else {
        matches
    }
}

#[component]
fn Chip(label: &'static str, fg: &'static str, bg: &'static str) -> Element {
    rsx! {
        text { color: fg, background_color: bg, " {label} " }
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
fn TopBar(project: &'static str, branch: &'static str, claim: &'static str) -> Element {
    rsx! {
        row { width: "100%", flex_shrink: 0, background_color: SURFACE, padding_x: 1,
            text { color: ACCENT, bold: true, "bokstav" }
            text { color: SUBTLE, " / " }
            text { color: SOFT, "{project}" }
            spacer {}
            text { color: OK, "● macbook-pro · nrun" }
            text { color: SUBTLE, " │ " }
            text { color: CYAN, "{branch}" }
            text { color: SUBTLE, " │ " }
            text { color: ACTION, "{claim}" }
        }
    }
}

#[component]
fn PromptTurn(message: &'static str, time: &'static str, dimmed: bool) -> Element {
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
        column { padding_left: 4,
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
fn ChoiceLine(
    selected: bool,
    key_label: &'static str,
    key_width: usize,
    label: &'static str,
    hint: &'static str,
    cmd_style: bool,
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
        row { width: "100%", background_color: bg, padding_x: 1,
            text { color: ACCENT, bold: true, "{caret}" }
            text { color: key_color, bold: true, "{padded_key}" }
            text { color: label_color, bold: selected, " {label}" }
            spacer {}
            text { color: SUBTLE, "{hint}" }
        }
    }
}

#[component]
fn Composer(width: usize, text_value: String, placeholder: &'static str, hint: String) -> Element {
    let empty = text_value.is_empty();
    let shown = if empty {
        placeholder.to_owned()
    } else {
        text_value
    };
    let text_color = if empty { SUBTLE } else { INK };
    rsx! {
        column { width: "100%", flex_shrink: 0,
            Rule { width, color: BORDER_STRONG }
            row { width: "100%", padding_x: 1,
                text { color: ACCENT, bold: true, "❯ " }
                text { color: text_color, "{shown}" }
                text { color: GROUND, background_color: ACCENT, " " }
                spacer {}
                text { color: SUBTLE, "{hint}" }
            }
            Rule { width, color: BORDER_STRONG }
        }
    }
}

#[component]
fn FooterBar(mode: Mode, context: &'static str, hints: &'static str) -> Element {
    let (label, fg, bg) = mode.badge();
    rsx! {
        row { width: "100%", flex_shrink: 0, padding_x: 1,
            Chip { label, fg, bg }
            text { color: SOFT, " claude-opus-4-6 · nrun" }
            text { color: SUBTLE, " · " }
            text { color: DIM, "{context}" }
            spacer {}
            text { color: SUBTLE, "{hints}" }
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
                column { width: left_w, padding_x: 1, padding_y: 1, gap: 1,
                    row { gap: 2,
                        column {
                            text { color: ACCENT, bold: true, " ▛▀▀▖" }
                            text { color: ACCENT, bold: true, " ▛▀▀▚" }
                            text { color: ACCENT, bold: true, " ▀▀▀▘" }
                        }
                        column {
                            text { color: INK, bold: true, "Welcome back, Brendan" }
                            text { color: DIM, "claude-opus-4-6 · Claude Code harness via nrun" }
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
                    padding_x: 1,
                    row {
                        text { color: ACCENT, bold: true, "Ready in nplan" }
                        spacer {}
                        text { color: SUBTLE, "/next" }
                    }
                    row {
                        text { color: ACTION, "client.tui.composer " }
                        text { color: INK, "Multi-line prompt & Esc cancel" }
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
                        text { color: SUBTLE, "/resume" }
                    }
                    row {
                        text { color: SOFT, "Fix SIGWINCH stdout resize on PTYs" }
                        spacer {}
                        text { color: SUBTLE, "14m ago" }
                    }
                }
            }
        }
    }
}

#[component]
fn WelcomeTips() -> Element {
    rsx! {
        row { width: "100%", padding_x: 1, gap: 3,
            column { flex_grow: 1,
                text { color: DIM, bold: true, "Tips for getting started" }
                row {
                    text { color: ACCENT, "› " }
                    text { color: SOFT, "Reference files with " }
                    text { color: CYAN, "@crates/bokstav-client/src/session.rs" }
                }
                row {
                    text { color: ACCENT, "› " }
                    text { color: SOFT, "Switch harnesses with " }
                    text { color: ACTION, "/harness" }
                    text { color: SUBTLE, " (Claude · Codex · Native)" }
                }
                row {
                    text { color: ACCENT, "› " }
                    text { color: SOFT, "Claim next ready task via " }
                    text { color: ACTION, "/next" }
                    text { color: SOFT, " or inspect " }
                    text { color: ACTION, "/workers" }
                }
                row {
                    text { color: ACCENT, "› " }
                    text { color: SOFT, "Switch demo views with " }
                    text { color: INK, bold: true, "F1–F4" }
                    text { color: SUBTLE, " or type " }
                    text { color: ACTION, "/" }
                    text { color: SUBTLE, " for slash palette" }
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
    }
}

#[component]
fn WelcomeView(cols: usize, rows: usize, spin_idx: u64) -> Element {
    let spinner = ["◐", "◓", "◑", "◒"][(spin_idx as usize) % 4];
    rsx! {
        column { flex_grow: 1, padding_x: 2, padding_top: 1,
            WelcomeBox { cols }
            column { margin_top: 1,
                WelcomeTips {}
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
                    text { color: SUBTLE, "^W attach" }
                }
                row {
                    text { color: OK, bold: true, "● " }
                    text { color: CYAN, "nrun/markdawn-ink " }
                    text { color: SOFT, "idle — 9/9 tests passed, pushed feat/dioxus-ink" }
                    spacer {}
                    text { color: SUBTLE, "4m ago" }
                }
                row {
                    text { color: ACCENT, bold: true, "? " }
                    text { color: ACTION, "q-014 " }
                    text { color: SOFT, "Should Esc cancel keep queued drafts or clear to kill-ring?" }
                    spacer {}
                    text { color: SUBTLE, "/questions" }
                }
            }
            spacer {}
            row { width: "100%", padding_x: 1,
                text { color: SUBTLE, "nrun daemon healthy · 2 active worktrees · 0 stale specs" }
                spacer {}
                text { color: SUBTLE, "Iosevka · {cols}×{rows}" }
            }
        }
    }
}

#[component]
fn SessionSummary() -> Element {
    rsx! {
        column { padding_x: 1, flex_shrink: 0,
            text { color: SOFT,
                text { color: ACCENT, bold: true, "● " }
                "Updated "
                text { color: CYAN, "SessionHandle::on_key" }
                " and "
                text { color: CYAN, "ComposerState::restore_draft" }
                " so "
                text { color: INK, bold: true, "Esc" }
                " cancels cleanly without dropping drafts:"
            }
            row { padding_left: 2,
                text { color: CYAN, "• " }
                text { color: SOFT,
                    "Sends "
                    text { color: SYNTAX_KW, "CancelTurn" }
                    " over WebTransport, clears "
                    text { color: CYAN, "turn_active" }
                    ", clamps cursor offset, and keeps queued prompts."
                }
            }
            row { padding_left: 2, gap: 1,
                Chip { label: "2/2 tests passed", fg: OK, bg: DIFF_ADD_BG }
                Chip { label: "[spec:bk:req:tui.cancel]", fg: ACTION, bg: ACTION_TINT }
            }
        }
    }
}

#[component]
fn SessionView(running: bool, spin_idx: u64, toast: Option<String>) -> Element {
    let spinner = ["✶", "✸", "✹", "✺", "✹", "✷"][(spin_idx as usize) % 6];
    let secs = 12 + (spin_idx / 4);
    rsx! {
        column { flex_grow: 1, padding_x: 1, padding_top: 1,
            PromptTurn {
                message: "Wire Esc cancellation in the TUI composer so an active nrun turn stops cleanly without dropping queued input, then run ./x test.",
                time: "20:42",
                dimmed: false,
            }
            row { padding_x: 1, margin_top: 1, flex_shrink: 0,
                text { color: WARN, "✦ " }
                text { color: SUBTLE, italic: true, "Thought for 2.4s — checked SessionHandle::on_key and ComposerState draft queue" }
                spacer {}
                text { color: SUBTLE, "^O expand" }
            }
            column { padding_x: 1, flex_shrink: 0,
                ToolHead { dot_color: OK, name: "Read", target: "crates/bokstav-client/src/session.rs", meta: "184 lines · 14ms", dimmed: false }
                row { padding_left: 2,
                    text { color: SUBTLE, "└ " }
                    text { color: DIM, "Read lines 88–184 · located " }
                    text { color: CYAN, "SessionHandle::cancel_turn()" }
                    text { color: DIM, " and " }
                    text { color: CYAN, "ComposerState::draft_snapshot()" }
                }
                ToolHead { dot_color: OK, name: "Update", target: "crates/bokstav-client/src/session.rs", meta: "+5 -1 · 31ms", dimmed: false }
                DiffBlock { lines: SESSION_DIFF, dimmed: false }
                ToolHead { dot_color: OK, name: "Update", target: "crates/bokstav-client/src/composer.rs", meta: "+3 -1 · 19ms", dimmed: false }
                DiffBlock { lines: COMPOSER_DIFF, dimmed: false }
                ToolHead { dot_color: OK, name: "Bash", target: "./x test --filter cancel_turn", meta: "exit 0 · 1.8s", dimmed: false }
                row { padding_left: 2,
                    text { color: SUBTLE, "└ " }
                    text { color: OK, "test session::tests::esc_cancels_turn_and_keeps_queued_draft ... ok" }
                }
                row { padding_left: 4,
                    text { color: OK, "test session::tests::repeated_esc_is_idempotent ... ok" }
                }
                row { padding_left: 4,
                    text { color: DIM, "test result: ok. 2 passed; 0 failed; 0 ignored; finished in 0.04s" }
                }
            }
            column { margin_top: 1, flex_shrink: 0,
                SessionSummary {}
            }
            spacer {}
            row { width: "100%", padding_x: 1, flex_shrink: 0,
                if let Some(msg) = toast {
                    text { color: ACCENT, bold: true, "● " }
                    text { color: SOFT, "{msg}" }
                } else if running {
                    text { color: WARN, bold: true, "{spinner} " }
                    text { color: WARN, "Auditing nplan spec coverage… " }
                    text { color: SUBTLE, "(esc to interrupt · {secs}s · ↓ 1.8k tokens)" }
                } else {
                    text { color: OK, bold: true, "● " }
                    text { color: DIM, "Turn idle · queued draft preserved" }
                }
                spacer {}
                text { color: SUBTLE, "1 queued prompt" }
            }
        }
    }
}

#[component]
fn ApprovalView(cols: usize, selected: usize, decision: Option<String>) -> Element {
    let rule_w = cols.saturating_sub(2);
    rsx! {
        column { flex_grow: 1, padding_x: 1, padding_top: 1,
            PromptTurn {
                message: "Regenerate the Gleam wire fixtures and verify Rust protocol compatibility before committing.",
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
                ToolHead { dot_color: OK, name: "Update", target: "crates/bokstav-protocol/src/frame.rs", meta: "+4 -0 · 15ms", dimmed: true }
                row { padding_left: 2,
                    text { color: SUBTLE, "└ Added Postcard variant ClientFrame::CancelTurn {{ turn_id, preserve_draft }}" }
                }
                ToolHead { dot_color: ACCENT, name: "Bash", target: "./x fixtures && ./x integration", meta: "awaiting approval", dimmed: true }
                row { padding_left: 2,
                    text { color: SUBTLE, "└ Waiting for confirmation on macbook-pro…" }
                }
            }
            spacer {}
            column { width: "100%",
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
                    text { color: CYAN, bold: true, "./x fixtures && ./x integration" }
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
                    }
                }
                row { width: "100%", padding_x: 1, margin_top: 1,
                    text { color: SUBTLE, "↑/↓ to select · Enter to confirm · 1/2/3 choose · Esc to cancel" }
                    spacer {}
                    text { color: SUBTLE, "supervised by nrun" }
                }
                Rule { width: rule_w, color: BORDER }
            }
        }
    }
}

#[component]
fn PaletteView(cols: usize) -> Element {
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
                    text { color: DIM, "└ pushed " }
                    text { color: CYAN, "feat/tui-composer" }
                    text { color: DIM, " to origin · clippy clean · 9/9 tests passed" }
                }
                row { width: "100%", margin_top: 1,
                    text { color: OK, bold: true, "● " }
                    text { color: INK, bold: true, "nplan audit " }
                    text { color: DIM, "0 proposals · 0 orphan refs · 67/67 rules shaped" }
                    spacer {}
                    text { color: SUBTLE, "20:45" }
                }
            }
            spacer {}
        }
    }
}

#[derive(Clone, Copy)]
struct AppState {
    screen: Signal<Screen>,
    mode: Signal<Mode>,
    draft: Signal<String>,
    selected: Signal<usize>,
    running: Signal<bool>,
    toast: Signal<Option<String>>,
    decision: Signal<Option<String>>,
}

impl AppState {
    fn switch_screen(mut self, target: Screen) {
        self.screen.set(target);
        match target {
            Screen::Welcome => {
                self.mode.set(Mode::Plan);
                self.draft.set(String::new());
            }
            Screen::Session => {
                self.mode.set(Mode::AcceptEdits);
                self.running.set(true);
                self.toast.set(None);
                self.draft.set(
                    "Now add a one-line toast in the status bar when a turn is cancelled"
                        .to_owned(),
                );
            }
            Screen::Approval => {
                self.mode.set(Mode::Approval);
                self.selected.set(0);
                self.decision.set(None);
            }
            Screen::Palette => {
                self.mode.set(Mode::Plan);
                self.selected.set(0);
                self.draft.set("/pl".to_owned());
            }
        }
    }

    fn handle_key(mut self, key: Key, app: dioxus_ink::runtime::App) {
        if key.is_release() {
            return;
        }
        match key.code {
            KeyCode::Function(1) => self.switch_screen(Screen::Welcome),
            KeyCode::Function(2) => self.switch_screen(Screen::Session),
            KeyCode::Function(3) => self.switch_screen(Screen::Approval),
            KeyCode::Function(4) => self.switch_screen(Screen::Palette),
            KeyCode::Tab if key.shift => {
                let next = (self.mode)().next();
                self.mode.set(next);
            }
            KeyCode::Up => self.move_selection(-1),
            KeyCode::Down => self.move_selection(1),
            KeyCode::Tab if (self.screen)() == Screen::Palette => {
                let list = filtered_commands(&(self.draft)());
                if let Some(entry) = list.get((self.selected)()) {
                    self.draft.set(entry.cmd.to_owned());
                }
            }
            KeyCode::Escape => self.handle_escape(),
            KeyCode::Enter => self.handle_enter(),
            KeyCode::Backspace => {
                let mut current = (self.draft)();
                current.pop();
                if (self.screen)() == Screen::Palette && !current.starts_with('/') {
                    self.screen.set(Screen::Welcome);
                }
                self.draft.set(current);
                self.selected.set(0);
            }
            KeyCode::Char('q') if (self.draft)().is_empty() && !key.ctrl && !key.meta => {
                app.exit(Ok(0));
            }
            KeyCode::Char(c @ '1'..='4')
                if (self.draft)().is_empty() && (self.screen)() != Screen::Approval =>
            {
                if let Some(target) = Screen::from_arg(&c.to_string()) {
                    self.switch_screen(target);
                }
            }
            KeyCode::Char(c @ '1'..='3') if (self.screen)() == Screen::Approval => {
                self.selected.set((c as u8 - b'1') as usize);
            }
            KeyCode::Char(ch) if !key.ctrl && !key.meta && (self.screen)() != Screen::Approval => {
                let mut next = (self.draft)();
                next.push(ch);
                if next.starts_with('/') && (self.screen)() != Screen::Palette {
                    self.screen.set(Screen::Palette);
                    self.selected.set(0);
                }
                self.draft.set(next);
            }
            _ => {}
        }
    }

    fn move_selection(mut self, delta: isize) {
        let len = match (self.screen)() {
            Screen::Approval => APPROVAL_CHOICES.len(),
            Screen::Palette => filtered_commands(&(self.draft)()).len(),
            _ => 0,
        };
        if len == 0 {
            return;
        }
        let next = ((self.selected)() as isize + delta).rem_euclid(len as isize) as usize;
        self.selected.set(next);
    }

    fn handle_escape(mut self) {
        match (self.screen)() {
            Screen::Session if (self.running)() => {
                self.running.set(false);
                self.toast.set(Some(
                    "Turn cancelled via Esc — queued draft preserved".to_owned(),
                ));
            }
            Screen::Approval => self.decision.set(Some("Rejected (Esc)".to_owned())),
            Screen::Palette => {
                self.screen.set(Screen::Session);
                self.draft.set(String::new());
            }
            _ => {}
        }
    }

    fn handle_enter(mut self) {
        match (self.screen)() {
            Screen::Approval => {
                let label = match (self.selected)() {
                    0 => "Approved once · running ./x fixtures",
                    1 => "Saved session rule in nrun policy",
                    _ => "Cancelled — waiting for instructions",
                };
                self.decision.set(Some(label.to_owned()));
            }
            Screen::Palette => {
                let list = filtered_commands(&(self.draft)());
                if let Some(entry) = list.get((self.selected)()) {
                    match entry.cmd {
                        "/clear" => self.switch_screen(Screen::Welcome),
                        "/diff" | "/plan" | "/ship" => {
                            self.screen.set(Screen::Session);
                            self.mode.set(Mode::AcceptEdits);
                            self.toast.set(Some(format!("Ran {}", entry.cmd)));
                            self.draft.set(String::new());
                        }
                        _ => self.draft.set(entry.cmd.to_owned()),
                    }
                }
            }
            Screen::Welcome | Screen::Session => {
                let text = (self.draft)();
                if text.starts_with('/') {
                    self.screen.set(Screen::Palette);
                    self.selected.set(0);
                } else if !text.is_empty() {
                    self.toast.set(Some(format!("Sent: {text}")));
                    self.draft.set(String::new());
                    self.screen.set(Screen::Session);
                }
            }
        }
    }
}

#[component]
fn BokstavCode() -> Element {
    let app = use_app();
    let (raw_cols, raw_rows) = use_window_size();
    let cols = raw_cols.max(80);
    let rows = raw_rows.max(24);
    let start = initial_screen();

    let state = AppState {
        screen: use_signal(|| start),
        mode: use_signal(|| match start {
            Screen::Session => Mode::AcceptEdits,
            Screen::Approval => Mode::Approval,
            Screen::Welcome | Screen::Palette => Mode::Plan,
        }),
        draft: use_signal(|| match start {
            Screen::Session => {
                "Now add a one-line toast in the status bar when a turn is cancelled".to_owned()
            }
            Screen::Palette => "/pl".to_owned(),
            Screen::Welcome | Screen::Approval => String::new(),
        }),
        selected: use_signal(|| 0usize),
        running: use_signal(|| true),
        toast: use_signal(|| None::<String>),
        decision: use_signal(|| None::<String>),
    };

    let anim = use_animation(Duration::from_millis(250), true);
    use_input(true, move |key| state.handle_key(key, app));

    let active = (state.screen)();
    let (project, branch, claim) = match active {
        Screen::Welcome => ("~/git/necessary/bokstav", "main", "nplan: 4 ready"),
        _ => ("bokstav", "feat/tui-composer", "client.tui.composer"),
    };
    let (context, footer_hints) = match active {
        Screen::Welcome => (
            "0/200k (0%) · $0.00",
            "Shift+Tab mode · F1-F4 screens · q quit",
        ),
        Screen::Session => (
            "41k/200k (21%) · $0.54",
            "Esc interrupt · Shift+Tab mode · F1-F4 screens",
        ),
        Screen::Approval => (
            "46k/200k (23%) · $0.61",
            "1/2/3 choose · Esc cancel · F1-F4 screens",
        ),
        Screen::Palette => (
            "46k/200k (23%) · $0.61",
            "↑/↓ select · Tab complete · Esc close",
        ),
    };
    let palette_items = if active == Screen::Palette {
        filtered_commands(&(state.draft)())
    } else {
        Vec::new()
    };

    rsx! {
        column { width: cols, height: rows, background_color: GROUND, color: INK,
            TopBar { project, branch, claim }
            match active {
                Screen::Welcome => rsx! { WelcomeView { cols, rows, spin_idx: anim.frame } },
                Screen::Session => rsx! { SessionView { running: (state.running)(), spin_idx: anim.frame, toast: (state.toast)() } },
                Screen::Approval => rsx! { ApprovalView { cols, selected: (state.selected)(), decision: (state.decision)() } },
                Screen::Palette => rsx! { PaletteView { cols } },
            }
            if active != Screen::Approval {
                Composer {
                    width: cols,
                    text_value: (state.draft)(),
                    placeholder: "Try \"claim client.tui.composer and wire Esc cancellation\"",
                    hint: match active {
                        Screen::Session => "Enter queue · Esc interrupt".to_owned(),
                        Screen::Palette => format!("{} matches · Tab complete · Esc close", palette_items.len()),
                        _ => "@file · /cmd · F1-F4 views".to_owned(),
                    },
                }
            }
            if active == Screen::Palette {
                column { width: "100%", flex_shrink: 0, margin_bottom: 1,
                    for (idx, item) in palette_items.iter().enumerate() {
                        ChoiceLine {
                            key: "{item.cmd}",
                            selected: idx == (state.selected)(),
                            key_label: item.cmd,
                            key_width: 11,
                            label: item.desc,
                            hint: item.hint,
                            cmd_style: true,
                        }
                    }
                }
            }
            FooterBar { mode: (state.mode)(), context, hints: footer_hints }
        }
    }
}

fn env_dim(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(default)
}

fn main() -> io::Result<()> {
    let is_tty = io::stdout().is_terminal();
    let base = Options::for_output(is_tty);
    if !is_tty {
        let options = Options {
            columns: env_dim("COLUMNS", 136),
            rows: env_dim("LINES", 38),
            alternate_screen: false,
            incremental: false,
            ..base
        };
        let view = Renderer::mount(VirtualDom::new(BokstavCode), io::stdout(), options)?;
        view.unmount()?;
        println!();
        return Ok(());
    }

    let options = Options {
        columns: 0,
        rows: 0,
        alternate_screen: true,
        incremental: true,
        ..base
    };
    run_with_options(BokstavCode, options)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mount_view(columns: usize, rows: usize) -> io::Result<Renderer<io::Sink>> {
        Renderer::mount(
            VirtualDom::new(BokstavCode),
            io::sink(),
            Options {
                columns,
                rows,
                ..Options::default()
            },
        )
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

    #[test]
    fn screen_mode_and_command_helpers() {
        assert!(Screen::from_arg("1") == Some(Screen::Welcome));
        assert!(Screen::from_arg("welcome") == Some(Screen::Welcome));
        assert!(Screen::from_arg("2") == Some(Screen::Session));
        assert!(Screen::from_arg("session") == Some(Screen::Session));
        assert!(Screen::from_arg("3") == Some(Screen::Approval));
        assert!(Screen::from_arg("approval") == Some(Screen::Approval));
        assert!(Screen::from_arg("4") == Some(Screen::Palette));
        assert!(Screen::from_arg("palette") == Some(Screen::Palette));
        assert!(Screen::from_arg("unknown").is_none());

        assert!(Mode::Plan.next() == Mode::AcceptEdits);
        assert!(Mode::AcceptEdits.next() == Mode::Approval);
        assert!(Mode::Approval.next() == Mode::Plan);

        assert_eq!(Mode::Plan.badge(), ("▸ plan mode", ACTION, ACTION_TINT));
        assert_eq!(
            Mode::AcceptEdits.badge(),
            ("▸▸ accept edits", OK, DIFF_ADD_BG)
        );
        assert_eq!(Mode::Approval.badge(), ("▲ approval", WARN, WARN_BG));

        let plan_matches = filtered_commands("/pl");
        assert_eq!(plan_matches.len(), 2);
        assert_eq!(plan_matches[0].cmd, "/plan");
        assert_eq!(plan_matches[1].cmd, "/plan-next");

        let ship_matches = filtered_commands("/ship");
        assert_eq!(ship_matches.len(), 1);
        assert_eq!(ship_matches[0].cmd, "/ship");

        let fallback = filtered_commands("/nonexistent");
        assert_eq!(fallback.len(), COMMANDS.len());

        let all = filtered_commands("/");
        assert_eq!(all.len(), COMMANDS.len());
    }

    #[test]
    fn welcome_screen_layout_and_mode_cycle() -> io::Result<()> {
        let mut view = mount_view(136, 38)?;
        let welcome = view.frame.plain();

        assert!(welcome.contains("bokstav / ~/git/necessary/bokstav"));
        assert!(welcome.contains("╭─── Bokstav Code v0.4.0 "));
        assert!(welcome.contains("Welcome back, Brendan"));
        assert!(welcome.contains("Ready in nplan"));
        assert!(welcome.contains("nrun connected"));
        assert!(welcome.contains("spec 67/67"));
        assert!(welcome.contains("F1-4 switch screen"));
        assert!(welcome.contains("Live on macbook-pro"));
        assert!(welcome.contains("▸ plan mode"));
        assert!(welcome.contains("Iosevka · 136×38"));

        view.input(Input::Key(shift_tab()))?;
        assert!(view.frame.plain().contains("▸▸ accept edits"));

        view.input(Input::Key(shift_tab()))?;
        assert!(view.frame.plain().contains("▲ approval"));

        view.input(Input::Key(shift_tab()))?;
        assert!(view.frame.plain().contains("▸ plan mode"));

        let mut release = shift_tab();
        release.kind = KeyKind::Release;
        view.input(Input::Key(release))?;
        assert!(view.frame.plain().contains("▸ plan mode"));

        view.unmount()?;
        Ok(())
    }

    #[test]
    fn session_screen_diffs_esc_cancel_and_draft_submit() -> io::Result<()> {
        let mut view = mount_view(136, 38)?;
        view.input(Input::Key(Key::press(KeyCode::Char('2'))))?;

        let session = view.frame.plain();
        assert!(session.contains("bokstav / bokstav"));
        assert!(session.contains("crates/bokstav-client/src/session.rs"));
        assert!(session.contains("Action::PreserveDraft"));
        assert!(session.contains("self.buffer.clear();"));
        assert!(session.contains("self.buffer = draft.text;"));
        assert!(session.contains("test result: ok. 2 passed"));
        assert!(session.contains("Auditing nplan spec coverage…"));
        assert!(session.contains("Now add a one-line toast"));
        assert!(session.contains("▸▸ accept edits"));

        view.input(Input::Key(Key::press(KeyCode::Escape)))?;
        let cancelled = view.frame.plain();
        assert!(cancelled.contains("Turn cancelled via Esc — queued draft preserved"));
        assert!(cancelled.contains("Now add a one-line toast"));

        view.input(Input::Key(Key::press(KeyCode::Enter)))?;
        let submitted = view.frame.plain();
        assert!(submitted.contains("Sent: Now add a one-line toast"));

        view.input(Input::Key(Key::press(KeyCode::Function(1))))?;
        assert!(view.frame.plain().contains("Welcome back, Brendan"));

        view.unmount()?;
        Ok(())
    }

    #[test]
    fn approval_screen_selection_shortcuts_and_decisions() -> io::Result<()> {
        let mut view = mount_view(136, 38)?;
        view.input(Input::Key(Key::press(KeyCode::Function(3))))?;

        let initial = view.frame.plain();
        assert!(initial.contains("Bash command"));
        assert!(initial.contains("./x fixtures && ./x integration"));
        assert!(initial.contains("Do you want to proceed?"));
        assert!(initial.contains("❯ 1. Yes"));
        assert!(initial.contains("▲ approval"));

        view.input(Input::Key(Key::press(KeyCode::Up)))?;
        assert!(
            view.frame
                .plain()
                .contains("❯ 3. No, and tell Bokstav what to do differently")
        );

        view.input(Input::Key(Key::press(KeyCode::Down)))?;
        assert!(view.frame.plain().contains("❯ 1. Yes"));
        view.input(Input::Key(Key::press(KeyCode::Enter)))?;
        assert!(
            view.frame
                .plain()
                .contains("Approved once · running ./x fixtures")
        );

        view.input(Input::Key(Key::press(KeyCode::Char('2'))))?;
        view.input(Input::Key(Key::press(KeyCode::Enter)))?;
        assert!(
            view.frame
                .plain()
                .contains("Saved session rule in nrun policy")
        );

        view.input(Input::Key(Key::press(KeyCode::Char('3'))))?;
        view.input(Input::Key(Key::press(KeyCode::Enter)))?;
        assert!(
            view.frame
                .plain()
                .contains("Cancelled — waiting for instructions")
        );

        view.input(Input::Key(Key::press(KeyCode::Escape)))?;
        assert!(view.frame.plain().contains("Rejected (Esc)"));

        view.unmount()?;
        Ok(())
    }

    #[test]
    fn palette_filtering_completion_and_command_execution() -> io::Result<()> {
        let mut view = mount_view(136, 38)?;

        type_text(&mut view, "/pl")?;
        let palette = view.frame.plain();
        assert!(palette.contains("◈ nplan client.tui"));
        assert!(palette.contains("2 matches · Tab complete · Esc close"));
        assert!(palette.contains("❯ /plan"));
        assert!(palette.contains("/plan-next"));

        view.input(Input::Key(Key::press(KeyCode::Down)))?;
        view.input(Input::Key(Key::press(KeyCode::Tab)))?;
        assert!(view.frame.plain().contains("❯ /plan-next"));

        view.input(Input::Key(Key::press(KeyCode::Function(4))))?;
        view.input(Input::Key(Key::press(KeyCode::Enter)))?;
        let after_plan = view.frame.plain();
        assert!(after_plan.contains("Ran /plan"));
        assert!(after_plan.contains("▸▸ accept edits"));

        type_text(&mut view, "/clear")?;
        view.input(Input::Key(Key::press(KeyCode::Enter)))?;
        assert!(view.frame.plain().contains("Welcome back, Brendan"));

        type_text(&mut view, "/")?;
        assert!(view.frame.plain().contains("◈ nplan client.tui"));
        view.input(Input::Key(Key::press(KeyCode::Backspace)))?;
        assert!(view.frame.plain().contains("Welcome back, Brendan"));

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
    fn styled_cells_and_compact_viewport() -> io::Result<()> {
        let mut out = Vec::new();
        let options = Options {
            columns: 100,
            rows: 30,
            alternate_screen: false,
            incremental: false,
            ..Options::for_output(true)
        };
        let view = Renderer::mount(VirtualDom::new(BokstavCode), &mut out, options)?;
        let plain = view.frame.plain();
        assert_eq!(view.frame.rows.len(), 30);
        assert!(plain.contains("bokstav / ~/git/necessary/bokstav"));
        assert!(plain.contains("Bokstav Code v0.4.0"));
        assert!(plain.contains("Iosevka · 100×30"));
        assert!(plain.contains("▸ plan mode"));

        let top_row = &view.frame.rows[0];
        assert_eq!(top_row.len(), 100);
        assert_eq!(top_row[1].symbol, "b");

        let body_row = &view.frame.rows[2];
        assert!(body_row.iter().any(|cell| cell.symbol == "╭"));
        assert!(body_row.iter().any(|cell| cell.symbol == "╮"));
        assert!(
            view.frame
                .rows
                .iter()
                .any(|row| row.iter().any(|cell| cell.symbol == "╰"))
        );

        view.unmount()?;

        let rendered = String::from_utf8_lossy(&out);
        assert!(rendered.contains("Bokstav Code"));
        assert!(rendered.contains("plan mode"));
        Ok(())
    }
}
