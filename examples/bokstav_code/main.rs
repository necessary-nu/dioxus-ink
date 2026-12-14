use dioxus_ink::{prelude::*, runtime::run_with_options};
use std::{
    collections::BTreeMap,
    io::{self, IsTerminal},
    time::Duration,
};

mod engine;
mod runtime_state;
mod runtime_views;
#[cfg(test)]
mod tests;
mod views;

use engine::{Screen, SessionEngine, filtered_commands, initial_screen};
use runtime_views::{
    McpView, ModelPickerView, NetworkApprovalView, QuestionView, ResumeView, RewindView,
    StatusView, SubagentSessionView, TasksView,
};
use views::{
    ApprovalView, ChoiceLine, CodeBlockRegistry, Composer, FooterBar, PaletteView, SessionView,
    TopBar, TurnSnapshot, WelcomeView,
};

pub(crate) const GROUND: &str = "#14162c";
pub(crate) const SURFACE: &str = "#1a1c39";
pub(crate) const PANEL: &str = "#232546";
pub(crate) const BORDER: &str = "#30335c";
pub(crate) const BORDER_STRONG: &str = "#484d82";
pub(crate) const INK: &str = "#f1f2f8";
pub(crate) const SOFT: &str = "#c9cce8";
pub(crate) const DIM: &str = "#9499c2";
pub(crate) const SUBTLE: &str = "#696d8a";
pub(crate) const ACCENT: &str = "#ff939c";
pub(crate) const ACCENT_TINT: &str = "#2d1d34";
pub(crate) const ACTION: &str = "#8e96ff";
pub(crate) const ACTION_TINT: &str = "#212550";
pub(crate) const OK: &str = "#8fd8b1";
pub(crate) const DIFF_ADD_BG: &str = "#172f31";
pub(crate) const DIFF_DEL_BG: &str = "#311c30";
pub(crate) const WARN: &str = "#f0c77a";
pub(crate) const WARN_BG: &str = "#2c2635";
pub(crate) const CYAN: &str = "#7bd5e8";
pub(crate) const CODE_CHROME: &str = "#0d0f20";
pub(crate) const CODE_BG: &str = "#1c1e3d";
pub(crate) const CODE_FG: &str = "#d6d9ef";
pub(crate) const CODE_LABEL: &str = "#8b90b8";
pub(crate) const SYNTAX_KW: &str = "#f2a7b8";
pub(crate) const SYNTAX_FN: &str = "#a6b8f5";
pub(crate) const SYNTAX_TYPE: &str = "#f0cfa0";
pub(crate) const SYNTAX_STR: &str = "#a8dfc1";
pub(crate) const SYNTAX_CONST: &str = "#d4b8f7";
pub(crate) const SYNTAX_ATTR: &str = "#9cd4e6";
pub(crate) const SYNTAX_COMMENT: &str = "#72779c";
pub(crate) const SELECT_BG: &str = "#3a4185";

#[derive(Clone, Copy)]
struct UiRefs {
    home: BoxRef,
    branch: BoxRef,
    claim: BoxRef,
    mode: BoxRef,
    composer: BoxRef,
    viewport: BoxRef,
    content: BoxRef,
    tools_toggle: BoxRef,
    bottom: BoxRef,
    approval: [BoxRef; 3],
    palette: [BoxRef; 5],
}

fn handle_code_block_click(
    eng: &mut SessionEngine,
    app: dioxus_ink::runtime::App,
    code_blocks: CodeBlockRegistry,
    x: usize,
    scrolled_y: usize,
) -> bool {
    let entries: Vec<_> = code_blocks
        .read()
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    for (key, target) in entries {
        if target
            .copy_ref
            .measure()
            .is_some_and(|m| m.contains(x, scrolled_y))
        {
            app.copy_to_clipboard(&target.source);
            let label = target.lang.as_deref().unwrap_or("code");
            eng.toast = Some(format!(
                "Copied {} lines ({label}) to clipboard",
                target.total_lines
            ));
            return true;
        }
        if target.collapsible
            && target
                .toggle_ref
                .measure()
                .is_some_and(|m| m.contains(x, scrolled_y))
        {
            eng.toggle_code_block(&key);
            return true;
        }
    }
    false
}

fn handle_mouse_click(
    eng: &mut SessionEngine,
    app: dioxus_ink::runtime::App,
    refs: UiRefs,
    code_blocks: CodeBlockRegistry,
    x: usize,
    y: usize,
) {
    if refs.home.contains(x, y) {
        eng.switch_screen(Screen::Welcome);
    } else if refs.branch.contains(x, y) {
        eng.switch_screen(Screen::Session);
    } else if refs.claim.contains(x, y) {
        eng.switch_screen(Screen::Palette);
    } else if refs.mode.contains(x, y) {
        eng.mode = eng.mode.next();
    } else if eng.screen == Screen::Session && refs.bottom.contains(x, y) {
        eng.jump_to_bottom();
    } else if eng.screen == Screen::Session && refs.viewport.contains(x, y) {
        let scrolled_y = y.saturating_add(eng.scroll_y);
        if refs
            .tools_toggle
            .measure()
            .is_some_and(|m| m.contains(x, scrolled_y))
        {
            eng.expanded_tools = !eng.expanded_tools;
        } else {
            handle_code_block_click(eng, app, code_blocks, x, scrolled_y);
        }
    } else if eng.screen == Screen::Approval {
        if let Some(idx) = refs.approval.iter().position(|c| c.contains(x, y)) {
            eng.click_approval_choice(idx);
        }
    } else if eng.screen == Screen::Palette {
        if let Some(idx) = refs.palette.iter().position(|c| c.contains(x, y)) {
            let total = filtered_commands(&eng.composer.text).len();
            let offset = palette_window_start(eng.selected, total, refs.palette.len());
            eng.click_palette_item(offset + idx);
        }
    } else if let Some(bounds) = refs.composer.measure()
        && bounds.contains(x, y)
    {
        eng.handle_mouse_click_composer(x.saturating_sub(bounds.x.max(0) as usize));
    }
}

fn handle_mouse_event(
    eng: &mut SessionEngine,
    app: dioxus_ink::runtime::App,
    refs: UiRefs,
    code_blocks: CodeBlockRegistry,
    mouse: Mouse,
) -> bool {
    if !matches!(mouse.kind, MouseKind::Drag(_) | MouseKind::Moved)
        && let (Some(vp), Some(content)) = (refs.viewport.measure(), refs.content.measure())
    {
        eng.sync_scroll_bounds(vp.height, content.height);
    }
    match mouse.kind {
        MouseKind::ScrollUp => {
            app.set_selection(None);
            eng.handle_mouse_scroll(true);
            true
        }
        MouseKind::ScrollDown => {
            app.set_selection(None);
            eng.handle_mouse_scroll(false);
            true
        }
        MouseKind::Down(MouseButton::Left) => {
            eng.drag_anchor = Some((mouse.x, mouse.y));
            eng.drag_moved = false;
            app.set_selection(None);
            false
        }
        MouseKind::Drag(MouseButton::Left) => {
            let Some(anchor) = eng.drag_anchor else {
                return false;
            };
            if (mouse.x, mouse.y) != anchor {
                eng.drag_moved = true;
                let mut sel = TextSelection::new(anchor, (mouse.x, mouse.y));
                if eng.screen == Screen::Session
                    && let Some(bounds) = refs.viewport.measure()
                    && bounds.contains(anchor.0, anchor.1)
                {
                    sel = sel.with_bounds(bounds);
                }
                app.set_selection(Some(sel));
            }
            false
        }
        MouseKind::Up(MouseButton::Left) => {
            let was_drag = eng.drag_moved;
            eng.drag_anchor = None;
            eng.drag_moved = false;
            if was_drag {
                if let Some(text) = app.selected_text().filter(|t| !t.trim().is_empty()) {
                    let chars = text.chars().count();
                    app.copy_to_clipboard(&text);
                    eng.toast = Some(format!("Copied {chars} chars to clipboard"));
                    return true;
                }
                return false;
            }
            handle_mouse_click(eng, app, refs, code_blocks, mouse.x, mouse.y);
            true
        }
        _ => false,
    }
}

#[component]
pub(crate) fn BokstavCode() -> Element {
    let app = use_app();
    use_hook(move || {
        app.set_selection_style(SelectionStyle::colors(SELECT_BG, Some(INK.into())));
    });
    let (raw_cols, raw_rows) = use_window_size();
    let cols = raw_cols.max(80);
    let rows = raw_rows.max(24);
    let snapshot_mode = !io::stdout().is_terminal() && cfg!(not(test));

    let mut engine =
        use_hook(|| CopyValue::new(SessionEngine::new(initial_screen(), snapshot_mode)));
    let code_blocks: CodeBlockRegistry = use_hook(|| CopyValue::new(BTreeMap::new()));
    let mut rev = use_signal(|| 0u64);

    let refs = UiRefs {
        home: use_box_ref(),
        branch: use_box_ref(),
        claim: use_box_ref(),
        mode: use_box_ref(),
        composer: use_box_ref(),
        viewport: use_box_ref(),
        content: use_box_ref(),
        tools_toggle: use_box_ref(),
        bottom: use_box_ref(),
        approval: [use_box_ref(), use_box_ref(), use_box_ref()],
        palette: [
            use_box_ref(),
            use_box_ref(),
            use_box_ref(),
            use_box_ref(),
            use_box_ref(),
        ],
    };

    let viewport_metrics = use_box_metrics(refs.viewport);
    let content_metrics = use_box_metrics(refs.content);
    if let (Some(vp), Some(content)) = (viewport_metrics, content_metrics) {
        engine.write().sync_scroll_bounds(vp.height, content.height);
    }

    let anim_active = {
        let eng = engine.read();
        eng.screen == Screen::Welcome
            || eng.is_streaming()
            || (eng.screen == Screen::SubagentSession && eng.runtime.subagent_running)
    };
    let anim = use_animation(Duration::from_millis(45), anim_active);
    let _ = rev();

    if anim.frame != engine.peek().last_tick {
        engine.write().advance_to(anim.frame);
    }

    use_input(true, move |key| {
        if let (Some(vp), Some(content)) = (refs.viewport.measure(), refs.content.measure()) {
            engine.write().sync_scroll_bounds(vp.height, content.height);
        }
        engine.write().handle_key(key, app);
        rev += 1;
    });
    use_paste(true, move |text| {
        engine.write().handle_paste(&text);
        rev += 1;
    });
    use_mouse(true, move |mouse| {
        let mut eng = engine.write();
        if handle_mouse_event(&mut eng, app, refs, code_blocks, mouse) {
            rev += 1;
        }
    });

    let eng = engine.read();
    let active = eng.screen;
    let mode = eng.mode;
    let streaming = eng.is_streaming();
    let (before, cursor_ch, after) = eng.composer.split_at_cursor();
    let before = before.to_owned();
    let cursor_ch = cursor_ch.to_owned();
    let after = after.to_owned();
    let empty = eng.composer.text.is_empty();
    let palette_items = if active == Screen::Palette {
        filtered_commands(&eng.composer.text)
    } else {
        Vec::new()
    };

    let latest = eng.latest_turn();
    let turn_blocks_len = latest.stream.blocks.len();
    let turn_cancelled = latest.cancelled;
    let turn_provisional = latest.stream.provisional_count();
    let turn_tokens = latest.stream.approx_tokens();
    let turn_count = eng.turns.len();
    let turns: Vec<TurnSnapshot> = eng
        .turns
        .iter()
        .map(|turn| TurnSnapshot {
            prompt: turn.prompt.clone(),
            time: turn.time,
            show_sample_tools: turn.show_sample_tools,
            blocks: turn.stream.blocks.clone(),
            streaming: !turn.stream.finished,
        })
        .collect();
    let scroll_y = eng.scroll_y;
    let max_scroll = eng.max_scroll;
    let auto_follow = eng.auto_follow;
    let queued_count = eng.queued.len();
    let expanded_tools = eng.expanded_tools;
    let expanded_code_blocks = eng.expanded_code_blocks.clone();
    let toast = eng.toast.clone();
    let selected = eng.selected;
    let decision = eng.decision.clone();
    let pending_cmd = eng.pending_cmd.clone();
    let runtime = eng.runtime.clone();
    let active_model = runtime.active_model_id();

    let gfx_tag = match use_graphics_protocol() {
        GraphicsProtocol::Sixel => " · sixel",
        GraphicsProtocol::Kitty => " · kitty",
        GraphicsProtocol::Auto | GraphicsProtocol::None => "",
    };
    let chrome = build_screen_chrome(
        active,
        &runtime,
        streaming,
        turn_blocks_len,
        turn_tokens,
        turn_count,
        palette_items.len(),
        gfx_tag,
    );
    let has_composer = matches!(
        active,
        Screen::Welcome
            | Screen::Session
            | Screen::Palette
            | Screen::SubagentSession
            | Screen::Tasks
    );
    let palette_start = palette_window_start(selected, palette_items.len(), refs.palette.len());
    let palette_slice: Vec<_> = palette_items
        .iter()
        .enumerate()
        .skip(palette_start)
        .take(refs.palette.len())
        .collect();
    drop(eng);

    rsx! {
        column { width: cols, height: rows, background_color: GROUND, color: INK,
            TopBar {
                project: chrome.project,
                branch: chrome.branch,
                claim: chrome.claim,
                nav_refs: [refs.home, refs.branch, refs.claim],
            }
            match active {
                Screen::Welcome => rsx! { WelcomeView { cols, rows, spin_idx: anim.frame / 4 } },
                Screen::Session => rsx! {
                    SessionView {
                        turns,
                        expanded_tools,
                        expanded_code_blocks,
                        code_blocks,
                        streaming,
                        cancelled: turn_cancelled,
                        block_count: turn_blocks_len,
                        provisional_blocks: turn_provisional,
                        tokens: turn_tokens,
                        queued_count,
                        scroll_y,
                        max_scroll,
                        auto_follow,
                        spin_idx: anim.frame / 3,
                        toast,
                        viewport_ref: refs.viewport,
                        content_ref: refs.content,
                        tools_toggle_ref: refs.tools_toggle,
                        bottom_ref: refs.bottom,
                    }
                },
                Screen::Approval => rsx! {
                    ApprovalView { cols, cmd: pending_cmd, selected, decision, choice_refs: refs.approval }
                },
                Screen::Palette => rsx! { PaletteView { cols } },
                Screen::Model => rsx! { ModelPickerView { cols, state: runtime, mode } },
                Screen::Question => rsx! { QuestionView { cols, state: runtime } },
                Screen::NetworkApproval => rsx! { NetworkApprovalView { cols, state: runtime } },
                Screen::SubagentSession => rsx! {
                    SubagentSessionView { cols, state: runtime, spin_idx: anim.frame / 3, toast }
                },
                Screen::Rewind => rsx! { RewindView { cols, state: runtime } },
                Screen::Resume => rsx! { ResumeView { cols, state: runtime } },
                Screen::Tasks => rsx! { TasksView { cols, state: runtime } },
                Screen::Mcp => rsx! { McpView { cols, state: runtime } },
                Screen::Status => rsx! { StatusView { cols, state: runtime } },
            }
            if has_composer {
                Composer {
                    width: cols,
                    before,
                    cursor_ch,
                    after,
                    empty,
                    placeholder: chrome.composer_placeholder,
                    hint: chrome.composer_hint,
                    input_ref: refs.composer,
                }
            }
            if active == Screen::Palette {
                column { width: "100%", flex_shrink: 0, margin_bottom: 1,
                    for (slot, (idx, item)) in palette_slice.into_iter().enumerate() {
                        ChoiceLine {
                            key: "{item.cmd}",
                            selected: idx == selected,
                            key_label: item.cmd,
                            key_width: 11,
                            label: item.desc,
                            hint: item.hint,
                            cmd_style: true,
                            row_ref: refs.palette[slot],
                        }
                    }
                }
            }
            FooterBar {
                mode,
                model: active_model,
                context: chrome.context,
                hints: chrome.footer_hints,
                mode_ref: refs.mode,
            }
        }
    }
}

struct ScreenChrome {
    project: &'static str,
    branch: &'static str,
    claim: &'static str,
    context: String,
    footer_hints: &'static str,
    composer_hint: String,
    composer_placeholder: &'static str,
}

#[allow(clippy::too_many_arguments)]
fn build_screen_chrome(
    active: Screen,
    runtime: &runtime_state::RuntimeUiState,
    streaming: bool,
    turn_blocks_len: usize,
    turn_tokens: usize,
    turn_count: usize,
    palette_len: usize,
    gfx_tag: &str,
) -> ScreenChrome {
    let (project, branch, claim) = match active {
        Screen::Welcome => ("~/git/necessary/bokstav", "main", "nplan: 4 ready"),
        Screen::Question | Screen::Rewind => ("bokstav", "feat/rewind", "client.tui.rewind"),
        Screen::NetworkApproval | Screen::Status => ("bokstav", "wt/release-sync", "release.sync"),
        Screen::SubagentSession => ("bokstav", "feat/subagents", "client.tui.timeline"),
        Screen::Resume => ("bokstav", "main", "3 running"),
        Screen::Tasks => ("bokstav", "main", "background tasks"),
        Screen::Mcp => ("bokstav", "main", "client.tui.mcp"),
        _ => ("bokstav", "feat/tui-composer", "client.tui.composer"),
    };
    let context = match active {
        Screen::Welcome => format!("0/200k (0%) · ready{gfx_tag}"),
        Screen::Session => {
            format!("{turn_blocks_len} blocks · {turn_tokens} tok · {turn_count} turns{gfx_tag}")
        }
        Screen::Approval | Screen::Palette => "46k/200k (23%) · $0.61".to_owned(),
        Screen::Model => format!(
            "{} · effort {} · cap ${:.2}",
            runtime.provider.label(),
            runtime.effort.label(),
            runtime.budget_cap_usd
        ),
        Screen::Question => format!("question {} of 2", runtime.question_step + 1),
        Screen::NetworkApproval => "52k/200k (26%) · high risk".to_owned(),
        Screen::SubagentSession => format!("44k/200k (22%) · {}/51 tests", runtime.subagent_passed),
        Screen::Rewind => format!("4 checkpoints · {}", runtime.rewind_scope.label()),
        Screen::Resume => format!("{} active · 42 saved", runtime.active_sessions.len()),
        Screen::Tasks => format!(
            "{} running · {} total",
            runtime.running_task_count(),
            runtime.tasks.len()
        ),
        Screen::Mcp => format!(
            "{}/{} MCP connected",
            runtime.connected_mcp_count(),
            runtime.mcp_servers.len()
        ),
        Screen::Status => format!(
            "{}/{} turns · ${:.2}/${:.2} · {} rules",
            runtime.turns_used,
            runtime.turns_cap,
            runtime.spent_usd,
            runtime.budget_cap_usd,
            runtime.rules.len()
        ),
    };
    let footer_hints = match active {
        Screen::Welcome => "Enter send · Shift+Tab mode · F1-F12 / /cmd · ^C quit",
        Screen::Session if streaming => "Enter queue · Esc interrupt · Wheel/PgUp scroll",
        Screen::Session => "Drag select · ^E code · /model /rewind /mcp /tasks",
        Screen::Approval => "1/2/3 choose · Enter confirm · Esc cancel · F1-F12",
        Screen::Palette => "↑/↓ select · Tab complete · Enter run · Esc close",
        Screen::Model => "Tab provider · ↑/↓ model · ←/→ effort · Enter apply · Esc",
        Screen::Question => "Space toggle · ←/→ step · Enter confirm · Esc skip",
        Screen::NetworkApproval => "1/2/3 choose · E edit params · Enter confirm · Esc deny",
        Screen::SubagentSession => "Enter steer live · ^T plan · Esc stop",
        Screen::Rewind => "↑/↓ checkpoint · Tab scope · Enter rewind · Esc cancel",
        Screen::Resume => "Type filter · Enter resume · ^F fork · ^R reconnect · Esc",
        Screen::Tasks => "↑/↓ select · K stop · C clear finished · Esc chat",
        Screen::Mcp => "↑/↓ server · Enter sign in · Space toggle · R reconnect",
        Screen::Status => "↑/↓ rule · X revoke · B raise budget · Esc close",
    };
    let composer_hint = match active {
        Screen::Session if streaming => "Enter queue · Esc interrupt".to_owned(),
        Screen::Session => "Enter send · /cmd · ^E code · ^O tools".to_owned(),
        Screen::Palette => format!("{palette_len} matches · Tab complete · Esc close"),
        Screen::SubagentSession => "Enter steer live · ^T plan · Esc stop".to_owned(),
        Screen::Tasks => "Enter send follow-up · K stop · Esc chat".to_owned(),
        _ => "Enter send · /demo · /model · /mcp · /tasks".to_owned(),
    };
    let composer_placeholder = match active {
        Screen::SubagentSession => "Type to steer the active subagent live…",
        Screen::Tasks => "Ask Bokstav anything — background tasks will keep running…",
        _ => "Ask Bokstav anything, or type /demo to stream markdawn…",
    };
    ScreenChrome {
        project,
        branch,
        claim,
        context,
        footer_hints,
        composer_hint,
        composer_placeholder,
    }
}

fn palette_window_start(selected: usize, total: usize, visible: usize) -> usize {
    if total <= visible {
        0
    } else {
        selected
            .saturating_sub(visible / 2)
            .min(total.saturating_sub(visible))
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
        exit_on_ctrl_c: false,
        max_fps: 60,
        ..base
    };
    run_with_options(BokstavCode, options)?;
    Ok(())
}
