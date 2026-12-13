use dioxus_ink::{prelude::*, runtime::run_with_options};
use std::{
    io::{self, IsTerminal},
    time::Duration,
};

mod engine;
#[cfg(test)]
mod tests;
mod views;

use engine::{Screen, SessionEngine, filtered_commands, initial_screen};
use views::{
    ApprovalView, ChoiceLine, Composer, FooterBar, PaletteView, SessionView, TopBar, TurnSnapshot,
    WelcomeView,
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
pub(crate) const SYNTAX_KW: &str = "#d49eff";

#[component]
pub(crate) fn BokstavCode() -> Element {
    let app = use_app();
    let (raw_cols, raw_rows) = use_window_size();
    let cols = raw_cols.max(80);
    let rows = raw_rows.max(24);
    let snapshot_mode = !io::stdout().is_terminal() && cfg!(not(test));

    let mut engine =
        use_hook(|| CopyValue::new(SessionEngine::new(initial_screen(), snapshot_mode)));
    let mut rev = use_signal(|| 0u64);

    let home_ref = use_box_ref();
    let branch_ref = use_box_ref();
    let claim_ref = use_box_ref();
    let mode_ref = use_box_ref();
    let composer_ref = use_box_ref();
    let viewport_ref = use_box_ref();
    let content_ref = use_box_ref();
    let tools_toggle_ref = use_box_ref();
    let bottom_ref = use_box_ref();
    let approval_refs = [use_box_ref(), use_box_ref(), use_box_ref()];
    let palette_refs = [use_box_ref(), use_box_ref(), use_box_ref(), use_box_ref()];

    let viewport_metrics = use_box_metrics(viewport_ref);
    let content_metrics = use_box_metrics(content_ref);
    if let (Some(vp), Some(content)) = (viewport_metrics, content_metrics) {
        engine.write().sync_scroll_bounds(vp.height, content.height);
    }

    let anim_active = {
        let eng = engine.read();
        eng.screen == Screen::Welcome || eng.is_streaming()
    };
    let anim = use_animation(Duration::from_millis(45), anim_active);
    let _ = rev();

    if anim.frame != engine.peek().last_tick {
        engine.write().advance_to(anim.frame);
    }

    use_input(true, move |key| {
        if let (Some(vp), Some(content)) = (viewport_ref.measure(), content_ref.measure()) {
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
        if let (Some(vp), Some(content)) = (viewport_ref.measure(), content_ref.measure()) {
            eng.sync_scroll_bounds(vp.height, content.height);
        }
        match mouse.kind {
            MouseKind::ScrollUp => eng.handle_mouse_scroll(true),
            MouseKind::ScrollDown => eng.handle_mouse_scroll(false),
            MouseKind::Down(MouseButton::Left) => {
                if home_ref.contains(mouse.x, mouse.y) {
                    eng.switch_screen(Screen::Welcome);
                } else if branch_ref.contains(mouse.x, mouse.y) {
                    eng.switch_screen(Screen::Session);
                } else if claim_ref.contains(mouse.x, mouse.y) {
                    eng.switch_screen(Screen::Palette);
                } else if mode_ref.contains(mouse.x, mouse.y) {
                    eng.mode = eng.mode.next();
                } else if eng.screen == Screen::Session && bottom_ref.contains(mouse.x, mouse.y) {
                    eng.jump_to_bottom();
                } else if eng.screen == Screen::Session
                    && viewport_ref.contains(mouse.x, mouse.y)
                    && tools_toggle_ref
                        .measure()
                        .is_some_and(|m| m.contains(mouse.x, mouse.y.saturating_add(eng.scroll_y)))
                {
                    eng.expanded_tools = !eng.expanded_tools;
                } else if eng.screen == Screen::Approval {
                    for (idx, choice) in approval_refs.iter().enumerate() {
                        if choice.contains(mouse.x, mouse.y) {
                            eng.click_approval_choice(idx);
                            break;
                        }
                    }
                } else if eng.screen == Screen::Palette
                    && let Some(idx) = palette_refs
                        .iter()
                        .position(|item| item.contains(mouse.x, mouse.y))
                {
                    eng.click_palette_item(idx);
                } else if eng.screen != Screen::Approval
                    && let Some(bounds) = composer_ref.measure()
                    && bounds.contains(mouse.x, mouse.y)
                {
                    let rel_x = mouse.x.saturating_sub(bounds.x.max(0) as usize);
                    eng.handle_mouse_click_composer(rel_x);
                }
            }
            _ => return,
        }
        rev += 1;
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
    let toast = eng.toast.clone();
    let selected = eng.selected;
    let decision = eng.decision.clone();
    let pending_cmd = eng.pending_cmd.clone();

    let (project, branch, claim) = match active {
        Screen::Welcome => ("~/git/necessary/bokstav", "main", "nplan: 4 ready"),
        _ => ("bokstav", "feat/tui-composer", "client.tui.composer"),
    };
    let context = match active {
        Screen::Welcome => "0/200k (0%) · ready".to_owned(),
        Screen::Session => {
            format!("{turn_blocks_len} blocks · {turn_tokens} tok · {turn_count} turns")
        }
        Screen::Approval | Screen::Palette => "46k/200k (23%) · $0.61".to_owned(),
    };
    let footer_hints = match active {
        Screen::Welcome => "Enter send · Shift+Tab mode · F1-F4 screens · ^C quit",
        Screen::Session if streaming => "Enter queue · Esc interrupt · Wheel/PgUp scroll",
        Screen::Session => "Enter send · /demo · Wheel/PgUp scroll · ^O details",
        Screen::Approval => "1/2/3 choose · Enter confirm · Esc cancel · F1-F4",
        Screen::Palette => "↑/↓ select · Tab complete · Enter run · Esc close",
    };
    let composer_hint = match active {
        Screen::Session if streaming => "Enter queue · Esc interrupt".to_owned(),
        Screen::Session => "Enter send · /cmd · ^O details".to_owned(),
        Screen::Palette => format!("{} matches · Tab complete · Esc close", palette_items.len()),
        _ => "Enter send · /demo · F1-F4 views".to_owned(),
    };
    drop(eng);

    rsx! {
        column { width: cols, height: rows, background_color: GROUND, color: INK,
            TopBar { project, branch, claim, nav_refs: [home_ref, branch_ref, claim_ref] }
            match active {
                Screen::Welcome => rsx! { WelcomeView { cols, rows, spin_idx: anim.frame / 4 } },
                Screen::Session => rsx! {
                    SessionView {
                        turns,
                        expanded_tools,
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
                        viewport_ref,
                        content_ref,
                        tools_toggle_ref,
                        bottom_ref,
                    }
                },
                Screen::Approval => rsx! {
                    ApprovalView { cols, cmd: pending_cmd, selected, decision, choice_refs: approval_refs }
                },
                Screen::Palette => rsx! { PaletteView { cols } },
            }
            if active != Screen::Approval {
                Composer {
                    width: cols,
                    before,
                    cursor_ch,
                    after,
                    empty,
                    placeholder: "Ask Bokstav anything, or type /demo to stream markdawn…",
                    hint: composer_hint,
                    input_ref: composer_ref,
                }
            }
            if active == Screen::Palette {
                column { width: "100%", flex_shrink: 0, margin_bottom: 1,
                    for (idx, item) in palette_items.iter().enumerate() {
                        ChoiceLine {
                            key: "{item.cmd}",
                            selected: idx == selected,
                            key_label: item.cmd,
                            key_width: 10,
                            label: item.desc,
                            hint: item.hint,
                            cmd_style: true,
                            row_ref: palette_refs[idx],
                        }
                    }
                }
            }
            FooterBar { mode, context, hints: footer_hints, mode_ref }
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
