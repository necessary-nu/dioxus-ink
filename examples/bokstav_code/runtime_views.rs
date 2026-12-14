use crate::{
    ACCENT, ACCENT_TINT, ACTION, ACTION_TINT, BORDER, BORDER_STRONG, CYAN, DIM, GROUND, INK, OK,
    PANEL, SOFT, SUBTLE, SURFACE, WARN, WARN_BG,
    engine::Mode,
    runtime_state::{
        CHECKPOINTS, Effort, McpState, Provider, Q1_OPTIONS, Q2_OPTIONS, RewindScope,
        RuntimeUiState, TaskStatus,
    },
};
use dioxus_ink::prelude::*;

#[component]
fn Hairline(width: usize, color: &'static str) -> Element {
    let line = "─".repeat(width.max(1));
    rsx! {
        text { color: color, wrap: "truncate-end", "{line}" }
    }
}

#[component]
fn Pill(label: String, fg: &'static str, bg: &'static str) -> Element {
    rsx! {
        row { flex_shrink: 0,
            text { color: fg, background_color: bg, " {label} " }
        }
    }
}

#[component]
fn DimmedContext(
    prompt: &'static str,
    time: &'static str,
    tool: &'static str,
    target: &'static str,
    detail: &'static str,
    status_color: &'static str,
    meta: &'static str,
) -> Element {
    rsx! {
        column { width: "100%", flex_shrink: 0, margin_top: 1,
            row { width: "100%", background_color: PANEL, padding_x: 1,
                text { color: SUBTLE, bold: true, "❯ " }
                row { flex_grow: 1, flex_shrink: 1,
                    text { color: DIM, "{prompt}" }
                }
                text { color: SUBTLE, " {time}" }
            }
            column { padding_x: 1, margin_top: 1,
                row { width: "100%",
                    text { color: SUBTLE, bold: true, "● " }
                    text { color: DIM, "{tool} " }
                    text { color: SUBTLE, "{target}" }
                    spacer {}
                    text { color: SUBTLE, "{meta}" }
                }
                row { padding_left: 2,
                    text { color: status_color, "└ {detail}" }
                }
            }
        }
    }
}

#[component]
fn SelectRow(selected: bool, key_str: String, label: String, hint: String) -> Element {
    let bg = selected.then_some(PANEL);
    let caret = if selected { "❯ " } else { "  " };
    let key_color = if selected { ACCENT } else { DIM };
    let label_color = if selected { INK } else { SOFT };
    rsx! {
        row { width: "100%", flex_shrink: 0, background_color: bg, padding_x: 1,
            text { color: ACCENT, bold: true, "{caret}" }
            text { color: key_color, bold: selected, "{key_str} " }
            text { color: label_color, bold: selected, "{label}" }
            spacer {}
            text { color: SUBTLE, "{hint}" }
        }
    }
}

/// 05 · Model & Provider Picker (/model)
#[component]
pub(crate) fn ModelPickerView(cols: usize, state: RuntimeUiState, mode: Mode) -> Element {
    let rule_w = cols.saturating_sub(2);
    let models = state.provider.models();
    let cap_str = format!("${:.2}", state.budget_cap_usd);
    let perm_label = match mode {
        Mode::Plan => "read-only",
        Mode::AcceptEdits => "accept edits",
        Mode::Approval => "ask always",
    };

    rsx! {
        column { flex_grow: 1, width: "100%", padding_x: 1,
            DimmedContext {
                prompt: "Wire Esc cancellation in the TUI composer so an active turn stops cleanly without dropping queued input.",
                time: "20:42",
                tool: "Bash",
                target: "./x test --filter cancel_turn",
                detail: "test result: ok. 2 passed; 0 failed",
                status_color: SUBTLE,
                meta: "exit 0 · 1.8s",
            }
            spacer {}
            column { width: "100%", flex_shrink: 0,
                Hairline { width: rule_w, color: ACTION }
                row { width: "100%", padding_x: 1,
                    text { color: INK, bold: true, "Model & Provider" }
                    text { color: SUBTLE, " · " }
                    text { color: DIM, "Switch harness, model, or reasoning effort" }
                    spacer {}
                    text { color: SUBTLE, "Tab switch provider" }
                }
                row { width: "100%", padding_x: 1, gap: 1,
                    for prov in Provider::ALL {
                        if prov == state.provider {
                            text { color: ACTION, background_color: ACTION_TINT, bold: true, " ● {prov.label()} " }
                        } else {
                            text { color: SOFT, " {prov.label()} " }
                        }
                    }
                }
                column { width: "100%", margin_top: 1,
                    for (idx, &(_, name, desc)) in models.iter().enumerate() {
                        SelectRow {
                            key: "{idx}",
                            selected: idx == state.model_idx,
                            key_str: format!("{}.", idx + 1),
                            label: name.to_owned(),
                            hint: desc.to_owned(),
                        }
                    }
                }
                column { width: "100%", padding_x: 1, margin_top: 1,
                    row { width: "100%",
                        text { color: DIM, "Reasoning effort:  " }
                        for (idx, eff) in Effort::ALL.iter().enumerate() {
                            if idx > 0 {
                                text { color: SUBTLE, " · " }
                            }
                            if *eff == state.effort {
                                text { color: CYAN, bold: true, "[{eff.label()}]" }
                            } else {
                                text { color: SUBTLE, "{eff.label()}" }
                            }
                        }
                        spacer {}
                        text { color: SUBTLE, "←/→ adjust" }
                    }
                    row { width: "100%",
                        text { color: DIM, "Permissions:       " }
                        text { color: OK, bold: true, "[{perm_label}]" }
                        text { color: SUBTLE, " · read-only · accept edits · ask always" }
                        spacer {}
                        text { color: SUBTLE, "Shift+Tab" }
                    }
                    row { width: "100%",
                        text { color: DIM, "Session cap:       " }
                        text { color: INK, bold: true, "{cap_str}" }
                        text { color: SUBTLE, " · " }
                        text { color: INK, "{state.turns_cap} turns" }
                        spacer {}
                        text { color: SUBTLE, "[B] edit limit" }
                    }
                }
                row { width: "100%", padding_x: 1, margin_top: 1,
                    for &(supported, cap) in state.provider.capabilities() {
                        if supported {
                            text { color: OK, "✓ " }
                            text { color: SUBTLE, "{cap}  " }
                        } else {
                            text { color: SUBTLE, "○ {cap}  " }
                        }
                    }
                    spacer {}
                    text { color: SUBTLE, "Enter apply · Esc cancel" }
                }
                Hairline { width: rule_w, color: BORDER }
            }
        }
    }
}

/// 06 · Ask User — Multiple-Choice Question (/ask)
#[component]
pub(crate) fn QuestionView(cols: usize, state: RuntimeUiState) -> Element {
    let rule_w = cols.saturating_sub(2);
    let step = state.question_step;
    let prompt_title = if step == 0 {
        "Which rewind options should /rewind offer by default?"
    } else {
        "When should Bokstav capture automatic file snapshots?"
    };
    let mode_hint = if step == 0 {
        "select all that apply"
    } else {
        "choose one"
    };

    rsx! {
        column { flex_grow: 1, width: "100%", padding_x: 1,
            DimmedContext {
                prompt: "Add a /rewind command so I can undo agent edits back to any turn.",
                time: "21:08",
                tool: "Question",
                target: "2 quick questions before implementing",
                detail: "Confirming rewind defaults…",
                status_color: ACTION,
                meta: "waiting for you",
            }
            spacer {}
            column { width: "100%", flex_shrink: 0,
                Hairline { width: rule_w, color: ACTION }
                row { width: "100%", padding_x: 1, gap: 1,
                    if step == 0 {
                        text { color: ACTION, background_color: ACTION_TINT, bold: true, " 1. Rewind scope " }
                        text { color: DIM, " 2. Snapshot timing " }
                    } else {
                        text { color: OK, " ✓ 1. Rewind scope " }
                        text { color: ACTION, background_color: ACTION_TINT, bold: true, " 2. Snapshot timing " }
                    }
                    text { color: SUBTLE, " Submit " }
                    spacer {}
                    text { color: DIM, "{mode_hint}" }
                }
                row { width: "100%", padding_x: 1, margin_top: 1,
                    text { color: INK, bold: true, "{prompt_title}" }
                }
                column { width: "100%", margin_top: 1,
                    if step == 0 {
                        for (idx, &(label, hint)) in Q1_OPTIONS.iter().enumerate() {
                            SelectRow {
                                key: "q1-{idx}",
                                selected: idx == state.question_cursor,
                                key_str: if state.q1_checked[idx] { "[x]".to_owned() } else { "[ ]".to_owned() },
                                label: label.to_owned(),
                                hint: hint.to_owned(),
                            }
                        }
                    } else {
                        for (idx, &(label, hint)) in Q2_OPTIONS.iter().enumerate() {
                            SelectRow {
                                key: "q2-{idx}",
                                selected: idx == state.question_cursor,
                                key_str: if state.q2_choice == idx { "(●)".to_owned() } else { "( )".to_owned() },
                                label: label.to_owned(),
                                hint: hint.to_owned(),
                            }
                        }
                    }
                }
                row { width: "100%", padding_x: 1, margin_top: 1,
                    text { color: SUBTLE, "Space toggle · ↑/↓ move · ←/→ switch question · Enter confirm · Esc cancel" }
                    spacer {}
                    text { color: SUBTLE, "question {step + 1} of 2" }
                }
                Hairline { width: rule_w, color: BORDER }
            }
        }
    }
}

/// 07 · High-Risk Approval & Editable Input (/network)
#[component]
pub(crate) fn NetworkApprovalView(cols: usize, state: RuntimeUiState) -> Element {
    let rule_w = cols.saturating_sub(2);
    let write_val = if state.net_write_to_repo {
        "true"
    } else {
        "false"
    };
    let write_color = if state.net_write_to_repo { ACCENT } else { OK };
    let edited_tag = if state.net_write_to_repo {
        " · default parameters"
    } else {
        " · edited locally"
    };
    let first_label = format!("Yes, run with edited parameters (write_to_repo: {write_val})");

    rsx! {
        column { flex_grow: 1, width: "100%", padding_x: 1,
            DimmedContext {
                prompt: "Fetch the latest markdawn release checksums from GitHub and update Cargo.lock.",
                time: "21:14",
                tool: "Network",
                target: "api.github.com:443",
                detail: "Flagged for review before sending external request…",
                status_color: ACCENT,
                meta: "needs approval",
            }
            spacer {}
            column { width: "100%", flex_shrink: 0,
                Hairline { width: rule_w, color: ACCENT }
                row { width: "100%", padding_x: 1,
                    text { color: ACCENT, bold: true, "Network request" }
                    text { color: SUBTLE, " · " }
                    text { color: CYAN, bold: true, "api.github.com:443" }
                    text { color: DIM, " (https)" }
                    spacer {}
                    Pill { label: "high risk".to_owned(), fg: ACCENT, bg: ACCENT_TINT }
                }
                row { width: "100%", padding_x: 1,
                    text { color: ACCENT, "Safety review: sends an authenticated request and writes fetched data into your repo." }
                }
                row { width: "100%", padding_x: 1, margin_top: 1,
                    text { color: DIM, "Parameters" }
                    text { color: SUBTLE, "{edited_tag}" }
                    spacer {}
                    text { color: CYAN, "[E] Toggle write_to_repo" }
                }
                column {
                    width: "100%",
                    border_style: "single",
                    border_top: false,
                    border_right: false,
                    border_bottom: false,
                    border_left: true,
                    border_color: BORDER_STRONG,
                    border_background_color: SURFACE,
                    background_color: SURFACE,
                    padding_x: 1,
                    margin_x: 1,
                    text { color: SOFT, "GET  https://api.github.com/repos/necessary-nu/markdawn/releases/latest" }
                    row {
                        text { color: DIM, "write_to_repo: " }
                        text { color: write_color, bold: true, "{write_val}" }
                        text { color: DIM, "   timeout: 10s" }
                    }
                }
                row { width: "100%", padding_x: 1, margin_top: 1,
                    text { color: INK, "Allow this request?" }
                }
                column { width: "100%",
                    SelectRow {
                        selected: state.net_selected == 0,
                        key_str: "1.".to_owned(),
                        label: first_label,
                        hint: "Enter".to_owned(),
                    }
                    SelectRow {
                        selected: state.net_selected == 1,
                        key_str: "2.".to_owned(),
                        label: "Yes, allow api.github.com:443 for this session".to_owned(),
                        hint: "session rule".to_owned(),
                    }
                    SelectRow {
                        selected: state.net_selected == 2,
                        key_str: "3.".to_owned(),
                        label: "No, and tell Bokstav what to do differently".to_owned(),
                        hint: "Esc".to_owned(),
                    }
                }
                row { width: "100%", padding_x: 1, margin_top: 1,
                    text { color: SUBTLE, "↑/↓ select · Enter confirm · E edit parameters · Esc deny" }
                    spacer {}
                    text { color: SUBTLE, "reviewed by guardian" }
                }
                Hairline { width: rule_w, color: BORDER }
            }
        }
    }
}

/// 08 · Live Session — Plan, Subagent & Steering (/subagent)
#[component]
pub(crate) fn SubagentSessionView(
    cols: usize,
    state: RuntimeUiState,
    spin_idx: u64,
    toast: Option<String>,
) -> Element {
    let spinner = ["✶", "✸", "✹", "✺"][(spin_idx as usize) % 4];
    let rule_left = "─".repeat(12);
    let rule_right = "─".repeat(cols.saturating_sub(56).max(4));
    let sub_done = !state.subagent_running || state.subagent_passed >= 51;
    let done_steps = if sub_done { 3 } else { 2 };
    let sub_dot = if sub_done { OK } else { WARN };
    let sub_meta = if sub_done {
        "done · 51/51".to_owned()
    } else {
        format!("running · {}/51", state.subagent_passed)
    };

    rsx! {
        column { flex_grow: 1, width: "100%", padding_x: 1,
            row { width: "100%", margin_top: 1, padding_x: 1,
                text { color: SUBTLE, "{rule_left} " }
                text { color: DIM, "Context compacted · 142k → 38k tokens" }
                text { color: SUBTLE, " {rule_right}" }
            }
            row { width: "100%", background_color: PANEL, padding_x: 1, margin_top: 1,
                text { color: ACCENT, bold: true, "❯ " }
                row { flex_grow: 1, flex_shrink: 1,
                    text { color: INK, bold: true, "Check the ACP auth error handling against the spec, pull BOK-48 from Linear, and run the driver test suite in a subagent." }
                }
                text { color: SUBTLE, " 21:22" }
            }
            if state.plan_visible {
                column { width: "100%", padding_x: 1, margin_top: 1,
                    row { width: "100%",
                        text { color: INK, bold: true, "Plan" }
                        text { color: SUBTLE, " · {done_steps} of 4 done" }
                        spacer {}
                        text { color: SUBTLE, "^T hide plan" }
                    }
                    text { color: OK, "  ✓ Check ACP auth error code (-32000) in protocol docs" }
                    text { color: OK, "  ✓ Fetch Linear issue BOK-48 and inspect attached screenshot" }
                    if sub_done {
                        text { color: OK, "  ✓ Run driver parity tests in subagent (51/51 passed)" }
                    } else {
                        text { color: WARN, "  ◐ Run driver parity tests in subagent ({state.subagent_passed}/51)" }
                    }
                    text { color: SUBTLE, "  ○ Summarize gaps and propose patch" }
                }
            }
            column { width: "100%", padding_x: 1, margin_top: 1,
                row { width: "100%",
                    text { color: OK, bold: true, "● " }
                    text { color: INK, bold: true, "Search " }
                    text { color: CYAN, "agentclientprotocol auth_required -32000" }
                    spacer {}
                    text { color: SUBTLE, "3 results · 410ms" }
                }
                text { color: DIM, "  └ Confirmed JSON-RPC -32000 requires re-authentication before starting a turn" }
                row { width: "100%",
                    text { color: OK, bold: true, "● " }
                    text { color: INK, bold: true, "Linear " }
                    text { color: CYAN, "BOK-48 · Subagent thread drilldown" }
                    spacer {}
                    text { color: SUBTLE, "124ms" }
                }
                text { color: DIM, "  └ High priority · Assigned to Brendan · 1 attached screenshot" }
                row { width: "100%",
                    text { color: sub_dot, bold: true, "● " }
                    text { color: INK, bold: true, "Agent " }
                    text { color: CYAN, "test-runner · gleam test" }
                    spacer {}
                    text { color: SUBTLE, "{sub_meta}" }
                }
                row { width: "100%", padding_left: 2,
                    text { color: SOFT, "└ Running driver normalizer tests ({state.subagent_passed}/51 passed)" }
                    spacer {}
                    text { color: ACTION, "[/tasks] inspect output" }
                }
            }
            for (idx, note) in state.subagent_notes.iter().enumerate() {
                row { key: "steer-{idx}", width: "100%", padding_x: 1, margin_top: 1,
                    text { color: CYAN, bold: true, "↳ Steered live: " }
                    text { color: INK, "{note}" }
                }
            }
            spacer {}
            row { width: "100%", padding_x: 1,
                if let Some(msg) = toast {
                    text { color: OK, bold: true, "✓ {msg}" }
                } else if !sub_done {
                    text { color: WARN, bold: true, "{spinner} Running subagent… " }
                    text { color: SUBTLE, "(Esc to stop · Enter steers live)" }
                } else {
                    text { color: OK, bold: true, "● Subagent finished (51/51 passed)" }
                }
                spacer {}
                Pill { label: "img: layout-diff.png".to_owned(), fg: ACTION, bg: ACTION_TINT }
            }
        }
    }
}

/// 09 · Rewind Checkpoints (/rewind)
#[component]
pub(crate) fn RewindView(cols: usize, state: RuntimeUiState) -> Element {
    let rule_w = cols.saturating_sub(2);
    let cp = &CHECKPOINTS[state.rewind_selected.min(CHECKPOINTS.len() - 1)];

    rsx! {
        column { flex_grow: 1, width: "100%", padding_x: 1,
            DimmedContext {
                prompt: "Refactor the guardian risk classifier to score network writes separately.",
                time: "21:18",
                tool: "Bash",
                target: "gleam test",
                detail: "2 tests failed in guardian_test.gleam",
                status_color: ACCENT,
                meta: "exit 1 · 2.1s",
            }
            spacer {}
            column { width: "100%", flex_shrink: 0,
                Hairline { width: rule_w, color: ACTION }
                row { width: "100%", padding_x: 1,
                    text { color: INK, bold: true, "Rewind" }
                    text { color: SUBTLE, " · " }
                    text { color: DIM, "Restore files and/or conversation to an earlier turn" }
                    spacer {}
                    text { color: SUBTLE, "{CHECKPOINTS.len()} checkpoints" }
                }
                column { width: "100%", margin_top: 1,
                    for (idx, item) in CHECKPOINTS.iter().enumerate() {
                        SelectRow {
                            key: "{idx}",
                            selected: idx == state.rewind_selected,
                            key_str: format!("{}.", idx + 1),
                            label: format!("{} · {}", item.time, item.label),
                            hint: item.hint.to_owned(),
                        }
                    }
                }
                row { width: "100%", padding_x: 1, margin_top: 1,
                    text { color: DIM, "Changes that will be reverted:" }
                }
                column {
                    width: "100%",
                    border_style: "single",
                    border_top: false,
                    border_right: false,
                    border_bottom: false,
                    border_left: true,
                    border_color: CYAN,
                    border_background_color: SURFACE,
                    background_color: SURFACE,
                    padding_x: 1,
                    margin_x: 1,
                    for (idx, &(kind, path, note)) in cp.files.iter().enumerate() {
                        {
                            let kcolor = match kind {
                                "D" => ACCENT,
                                "M" => WARN,
                                _ => OK,
                            };
                            rsx! {
                                row { key: "{idx}",
                                    text { color: kcolor, bold: true, "{kind}  " }
                                    text { color: SOFT, "{path} " }
                                    text { color: SUBTLE, "{note}" }
                                }
                            }
                        }
                    }
                }
                row { width: "100%", padding_x: 1, margin_top: 1,
                    for scope in [RewindScope::FilesAndChat, RewindScope::FilesOnly, RewindScope::ChatOnly] {
                        if scope == state.rewind_scope {
                            text { color: CYAN, bold: true, "● {scope.label()}   " }
                        } else {
                            text { color: DIM, "○ {scope.label()}   " }
                        }
                    }
                    spacer {}
                    text { color: SUBTLE, "Tab change scope" }
                }
                row { width: "100%", padding_x: 1, margin_top: 1,
                    text { color: SUBTLE, "↑/↓ pick checkpoint · Tab scope · Enter rewind · Esc cancel" }
                    spacer {}
                    text { color: SUBTLE, "git snapshot {cp.oid}" }
                }
                Hairline { width: rule_w, color: BORDER }
            }
        }
    }
}

/// 10 · Sessions — Switch, Resume & Search (/resume)
#[component]
pub(crate) fn ResumeView(cols: usize, state: RuntimeUiState) -> Element {
    let rule_w = cols.saturating_sub(2);
    let saved = state.filtered_saved_sessions();
    let sel = state.resume_selected.min(saved.len().saturating_sub(1));

    rsx! {
        column { flex_grow: 1, width: "100%", padding_x: 1,
            row { width: "100%", padding_x: 1, margin_top: 1,
                text { color: INK, bold: true, "Sessions" }
                text { color: SUBTLE, " · " }
                text { color: DIM, "Switch active sessions, reconnect, or search past transcripts" }
                spacer {}
                text { color: SUBTLE, "type to filter" }
            }
            Hairline { width: rule_w, color: ACTION }
            row { width: "100%", background_color: SURFACE, padding_x: 1,
                text { color: ACCENT, bold: true, "/ " }
                text { color: INK, "{state.resume_query}" }
                text { color: GROUND, background_color: ACCENT, " " }
                spacer {}
                text { color: DIM, "All repos · {saved.len()} matches" }
            }
            Hairline { width: rule_w, color: BORDER }
            column { width: "100%", padding_x: 1, margin_top: 1,
                text { color: DIM, bold: true, "ACTIVE SESSIONS" }
                for (idx, row_item) in state.active_sessions.iter().enumerate() {
                    {
                        let bg = row_item.disconnected.then_some(ACCENT_TINT);
                        let dot = if row_item.disconnected { "✖" } else { "●" };
                        let dot_color = if row_item.disconnected { ACCENT } else { OK };
                        let right = if row_item.disconnected {
                            "[Ctrl+R] Reconnect"
                        } else {
                            row_item.repo
                        };
                        let right_color = if row_item.disconnected { ACCENT } else { DIM };
                        let title_col = format!("{:<44}", row_item.title);
                        let harness_col = format!("{:<16}", row_item.harness);
                        rsx! {
                            row { key: "act-{idx}", width: "100%", background_color: bg,
                                text { color: dot_color, bold: true, "{dot} " }
                                text { color: if row_item.disconnected { ACCENT } else { INK }, "{title_col}" }
                                text { color: CYAN, "{harness_col}" }
                                text { color: if row_item.disconnected { ACCENT } else { WARN }, "{row_item.status}" }
                                spacer {}
                                text { color: right_color, bold: row_item.disconnected, "{right}" }
                            }
                        }
                    }
                }
            }
            Hairline { width: rule_w, color: BORDER }
            column { width: "100%", padding_x: 1, margin_top: 1,
                row { width: "100%",
                    text { color: DIM, bold: true, "RECENT SESSIONS" }
                    spacer {}
                    if !state.resume_query.is_empty() {
                        text { color: SUBTLE, "showing matches for \"{state.resume_query}\"" }
                    }
                }
                for (idx, item) in saved.iter().enumerate() {
                    {
                        let is_sel = idx == sel;
                        let bg = is_sel.then_some(PANEL);
                        let caret = if is_sel { "❯ " } else { "  " };
                        let title_col = format!("{:<46}", item.title);
                        let harness_col = format!("{:<14}", item.harness);
                        let msgs = format!("{:>3} msgs", item.msgs);
                        rsx! {
                            column { key: "sav-{idx}", width: "100%",
                                row { width: "100%", background_color: bg,
                                    text { color: ACCENT, bold: true, "{caret}" }
                                    text { color: if is_sel { INK } else { SOFT }, bold: is_sel, "{title_col}" }
                                    text { color: CYAN, "{harness_col}" }
                                    spacer {}
                                    text { color: DIM, "{msgs}  " }
                                    text { color: DIM, "{item.age}" }
                                }
                                if is_sel {
                                    column {
                                        width: "100%",
                                        border_style: "single",
                                        border_top: false,
                                        border_right: false,
                                        border_bottom: false,
                                        border_left: true,
                                        border_color: ACTION,
                                        border_background_color: SURFACE,
                                        background_color: SURFACE,
                                        padding_x: 1,
                                        margin_left: 2,
                                        text { color: SUBTLE, "{item.repo} · branch {item.branch}" }
                                        for (m_idx, &(speaker, snippet)) in item.matches.iter().enumerate() {
                                            row { key: "m-{m_idx}",
                                                text { color: DIM, "  {speaker} " }
                                                text { color: SOFT, "{snippet}" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            spacer {}
            row { width: "100%", padding_x: 1,
                text { color: SUBTLE, "Enter resume · ^F fork · ^R reconnect · Backspace edit filter · Esc close" }
                spacer {}
                text { color: SUBTLE, "42 saved sessions" }
            }
            Hairline { width: rule_w, color: BORDER }
        }
    }
}

/// 11 · Background Tasks & Terminals (/tasks)
#[component]
pub(crate) fn TasksView(cols: usize, state: RuntimeUiState) -> Element {
    let rule_w = cols.saturating_sub(2);
    let running = state.running_task_count();
    let sel_task = state.tasks.get(state.task_selected);

    rsx! {
        column { flex_grow: 1, width: "100%", padding_x: 1,
            row { width: "100%", padding_x: 1, margin_top: 1,
                text { color: INK, bold: true, "Background Tasks" }
                text { color: SUBTLE, " · " }
                text { color: DIM, "Shells and subagents running while you keep working" }
                spacer {}
                Pill { label: format!("{running} running"), fg: WARN, bg: WARN_BG }
            }
            Hairline { width: rule_w, color: WARN }
            row { flex_grow: 1, width: "100%", padding_x: 1, margin_top: 1, gap: 2,
                column { width: 52, flex_shrink: 0,
                    row { width: "100%",
                        text { color: SUBTLE, "  TASK                      STATUS      TIME" }
                    }
                    column { width: "100%", margin_top: 1,
                        for (idx, task) in state.tasks.iter().enumerate() {
                            {
                                let is_sel = idx == state.task_selected;
                                let caret = if is_sel { "❯ " } else { "  " };
                                let (st_txt, st_col) = match task.status {
                                    TaskStatus::Running => ("◐ running", WARN),
                                    TaskStatus::Exited(0) => ("✓ exit 0 ", OK),
                                    TaskStatus::Exited(_) => ("✖ failed ", ACCENT),
                                    TaskStatus::Stopped => ("■ stopped", SUBTLE),
                                };
                                let name_col = format!("{:<25}", task.name);
                                let time_col = format!("{:>7}", task.elapsed);
                                rsx! {
                                    row { key: "t-{idx}", width: "100%", background_color: is_sel.then_some(PANEL),
                                        text { color: ACCENT, bold: true, "{caret}" }
                                        text { color: if is_sel { INK } else { SOFT }, bold: is_sel, "{name_col}" }
                                        text { color: st_col, "{st_txt} " }
                                        text { color: DIM, "{time_col}" }
                                    }
                                }
                            }
                        }
                    }
                    spacer {}
                    text { color: SUBTLE, "K stop task · C clear finished · Esc back" }
                }
                column {
                    flex_grow: 1,
                    flex_shrink: 1,
                    border_style: "single",
                    border_top: false,
                    border_right: false,
                    border_bottom: false,
                    border_left: true,
                    border_color: BORDER,
                    border_background_color: GROUND,
                    padding_left: 2,
                    if let Some(task) = sel_task {
                        row { width: "100%",
                            text { color: CYAN, bold: true, "{task.name}" }
                            spacer {}
                            text { color: DIM, "{task.cwd}" }
                        }
                        column { flex_grow: 1, width: "100%", background_color: SURFACE, padding_x: 1, margin_top: 1,
                            for (idx, &(is_ok, ref line)) in task.output.iter().enumerate() {
                                text { key: "o-{idx}", color: if is_ok { OK } else { DIM }, "{line}" }
                            }
                            if task.status == TaskStatus::Running {
                                text { color: WARN, "◐ Watching for changes…" }
                            }
                        }
                    } else {
                        text { color: DIM, "No background tasks running." }
                    }
                }
            }
            Hairline { width: rule_w, color: BORDER }
        }
    }
}

/// 12 · MCP Servers & OAuth Login (/mcp)
#[component]
pub(crate) fn McpView(cols: usize, state: RuntimeUiState) -> Element {
    let rule_w = cols.saturating_sub(2);
    let connected = state.connected_mcp_count();
    let total = state.mcp_servers.len();
    let srv = &state.mcp_servers[state.mcp_selected.min(total - 1)];

    rsx! {
        column { flex_grow: 1, width: "100%", padding_x: 1,
            DimmedContext {
                prompt: "Open the Bokstav Code canvas on Doop and add the /rewind screen.",
                time: "21:31",
                tool: "Doop",
                target: "get_canvas · Bokstav Code — TUI",
                detail: "Doop session expired — run /mcp to sign in again",
                status_color: ACCENT,
                meta: "sign-in required",
            }
            spacer {}
            column { width: "100%", flex_shrink: 0,
                Hairline { width: rule_w, color: if srv.state == McpState::NeedsAuth { ACCENT } else { ACTION } }
                row { width: "100%", padding_x: 1,
                    text { color: INK, bold: true, "MCP Servers" }
                    text { color: SUBTLE, " · " }
                    text { color: DIM, "Manage connected tools, resources, and authentication" }
                    spacer {}
                    text { color: DIM, "{connected}/{total} connected" }
                }
                column { width: "100%", padding_x: 1, margin_top: 1,
                    text { color: SUBTLE, "  SERVER        TYPE    STATUS                TOOLS" }
                    for (idx, item) in state.mcp_servers.iter().enumerate() {
                        {
                            let is_sel = idx == state.mcp_selected;
                            let caret = if is_sel { "❯ " } else { "  " };
                            let (st_txt, st_col) = match item.state {
                                McpState::Connected => ("● connected       ", OK),
                                McpState::NeedsAuth => ("✖ sign-in required", ACCENT),
                                McpState::Disabled => ("○ disabled        ", SUBTLE),
                            };
                            let name_col = format!("{:<14}", item.name);
                            let trans_col = format!("{:<8}", item.transport);
                            rsx! {
                                row { key: "mcp-{idx}", width: "100%", background_color: is_sel.then_some(PANEL),
                                    text { color: ACCENT, bold: true, "{caret}" }
                                    text { color: if is_sel { INK } else { SOFT }, bold: is_sel, "{name_col}" }
                                    text { color: DIM, "{trans_col}" }
                                    text { color: st_col, bold: item.state == McpState::NeedsAuth, "{st_txt}    " }
                                    text { color: if item.state == McpState::NeedsAuth { ACCENT } else { DIM }, "{item.detail}" }
                                }
                            }
                        }
                    }
                }
                column {
                    width: "100%",
                    border_style: "single",
                    border_top: false,
                    border_right: false,
                    border_bottom: false,
                    border_left: true,
                    border_color: if srv.state == McpState::NeedsAuth { ACCENT } else { OK },
                    border_background_color: SURFACE,
                    background_color: SURFACE,
                    padding_x: 1,
                    margin_x: 1,
                    margin_top: 1,
                    row { width: "100%",
                        text { color: INK, bold: true, "{srv.name} · " }
                        text { color: if srv.state == McpState::NeedsAuth { ACCENT } else { OK },
                            if srv.state == McpState::NeedsAuth { "Authentication required" } else if srv.state == McpState::Connected { "Connected" } else { "Disabled" }
                        }
                        spacer {}
                        text { color: DIM, "{srv.endpoint}" }
                    }
                    if let Some(url) = &srv.auth_url && srv.state == McpState::NeedsAuth {
                        text { color: SOFT, "Your OAuth session expired. Open the browser to re-authenticate and resume automatically." }
                        text { color: ACTION, underline: true, "{url}" }
                    } else {
                        text { color: DIM, "Status: {srv.detail} · Press R to reconnect or Space to toggle." }
                    }
                }
                column { width: "100%", margin_top: 1,
                    SelectRow {
                        selected: state.mcp_action == 0,
                        key_str: "1.".to_owned(),
                        label: format!("Sign in to {} in your browser", srv.name),
                        hint: "Enter".to_owned(),
                    }
                    SelectRow {
                        selected: state.mcp_action == 1,
                        key_str: "2.".to_owned(),
                        label: "Reconnect server".to_owned(),
                        hint: "R".to_owned(),
                    }
                    SelectRow {
                        selected: state.mcp_action == 2,
                        key_str: "3.".to_owned(),
                        label: "Disable server for this session".to_owned(),
                        hint: "Space".to_owned(),
                    }
                }
                row { width: "100%", padding_x: 1, margin_top: 1,
                    text { color: SUBTLE, "↑/↓ select server · Enter sign in · Space enable/disable · R reconnect · Esc close" }
                    spacer {}
                    text { color: SUBTLE, "{total} configured" }
                }
                Hairline { width: rule_w, color: BORDER }
            }
        }
    }
}

/// 13 · Usage, Permissions & Worktree Status (/status)
#[component]
pub(crate) fn StatusView(cols: usize, state: RuntimeUiState) -> Element {
    let rule_w = cols.saturating_sub(2);
    let pct_budget = ((state.spent_usd / state.budget_cap_usd.max(0.01)) * 100.0).round() as usize;
    let filled_b = (pct_budget.min(100) * 20) / 100;
    let bar_b = format!("{}{}", "█".repeat(filled_b), "░".repeat(20 - filled_b));

    let pct_turns = (state.turns_used * 100) / state.turns_cap.max(1);
    let filled_t = (pct_turns.min(100) * 20) / 100;
    let bar_t = format!("{}{}", "█".repeat(filled_t), "░".repeat(20 - filled_t));

    rsx! {
        column { flex_grow: 1, width: "100%", padding_x: 1,
            row { width: "100%", padding_x: 1, margin_top: 1,
                text { color: INK, bold: true, "Session Status" }
                text { color: SUBTLE, " · " }
                text { color: DIM, "Usage, budget limit, and active permission rules" }
                spacer {}
                Pill {
                    label: format!("${:.2} / ${:.2}", state.spent_usd, state.budget_cap_usd),
                    fg: WARN,
                    bg: WARN_BG,
                }
            }
            Hairline { width: rule_w, color: ACTION }
            column { width: "100%", padding_x: 1, margin_top: 1,
                row { width: "100%",
                    text { color: DIM, bold: true, "USAGE & BUDGET" }
                    spacer {}
                    text { color: SUBTLE, "[B] raise limit" }
                }
                row { width: "100%", margin_top: 1, gap: 4,
                    row {
                        text { color: DIM, "Budget: " }
                        text { color: WARN, bold: true, "${state.spent_usd:.2} / ${state.budget_cap_usd:.2}  " }
                        text { color: WARN, "{bar_b} {pct_budget}%" }
                    }
                    row {
                        text { color: DIM, "Turns: " }
                        text { color: INK, bold: true, "{state.turns_used} / {state.turns_cap}  " }
                        text { color: CYAN, "{bar_t} {pct_turns}%" }
                    }
                }
                row { width: "100%", gap: 3,
                    text { color: SOFT, "Input: 184.2k" }
                    text { color: SOFT, "Output: 29.4k" }
                    text { color: OK, "Cache read: 1.41M" }
                    text { color: CYAN, "Cache write: 68.9k" }
                    spacer {}
                    text { color: SUBTLE, "Pauses automatically at ${state.budget_cap_usd:.2}" }
                }
            }
            Hairline { width: rule_w, color: BORDER }
            column { width: "100%", padding_x: 1, margin_top: 1,
                row { width: "100%",
                    text { color: DIM, bold: true, "ACTIVE PERMISSION RULES" }
                    spacer {}
                    text { color: SUBTLE, "Block rules always take priority" }
                }
                text { color: SUBTLE, "  ACTION  SCOPE      RULE" }
                for (idx, rule) in state.rules.iter().enumerate() {
                    {
                        let is_sel = idx == state.rule_selected;
                        let caret = if is_sel { "❯ " } else { "  " };
                        let (act_txt, act_col) = if rule.allow {
                            ("Allow ", OK)
                        } else {
                            ("Block ", ACCENT)
                        };
                        let scope_col = format!("{:<10}", rule.scope);
                        let right = if rule.locked { "locked" } else { "[X] revoke" };
                        let right_col = if is_sel && !rule.locked { ACCENT } else { SUBTLE };
                        rsx! {
                            row { key: "r-{idx}", width: "100%", background_color: is_sel.then_some(PANEL),
                                text { color: ACCENT, bold: true, "{caret}" }
                                text { color: act_col, bold: true, "{act_txt}  " }
                                text { color: if rule.scope == "session" { CYAN } else if rule.scope == "this turn" { WARN } else { DIM }, "{scope_col} " }
                                text { color: if is_sel { INK } else { SOFT }, "{rule.target}" }
                                spacer {}
                                text { color: right_col, "{right}" }
                            }
                        }
                    }
                }
            }
            Hairline { width: rule_w, color: BORDER }
            column { width: "100%", padding_x: 1, margin_top: 1,
                text { color: DIM, bold: true, "WORKTREE & RECOVERY" }
                row {
                    text { color: WARN, "● " }
                    text { color: SOFT, "Worktree " }
                    text { color: CYAN, ".worktrees/release-sync" }
                    text { color: SOFT, " preserved — 2 uncommitted changes will not be auto-deleted on exit." }
                }
                row {
                    text { color: OK, "● " }
                    text { color: DIM, "Draft protection enabled — interrupted or timed-out prompts are kept in the composer, never resent silently." }
                }
            }
            spacer {}
            row { width: "100%", padding_x: 1,
                text { color: SUBTLE, "↑/↓ select rule · X revoke · B raise budget · Esc back to chat" }
                spacer {}
                text { color: SUBTLE, "{state.active_model_id()} · {state.provider.label()}" }
            }
            Hairline { width: rule_w, color: BORDER }
        }
    }
}
