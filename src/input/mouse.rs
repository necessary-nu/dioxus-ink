#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseKind {
    Down(MouseButton),
    Up(MouseButton),
    Drag(MouseButton),
    Moved,
    ScrollUp,
    ScrollDown,
    ScrollLeft,
    ScrollRight,
}

/// Terminal mouse event in 0-based viewport cell coordinates (`x` column, `y` row).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mouse {
    pub kind: MouseKind,
    pub x: usize,
    pub y: usize,
    pub shift: bool,
    pub ctrl: bool,
    pub meta: bool,
}

impl Mouse {
    pub fn down(button: MouseButton, x: usize, y: usize) -> Self {
        Self {
            kind: MouseKind::Down(button),
            x,
            y,
            shift: false,
            ctrl: false,
            meta: false,
        }
    }

    pub fn up(button: MouseButton, x: usize, y: usize) -> Self {
        Self {
            kind: MouseKind::Up(button),
            x,
            y,
            shift: false,
            ctrl: false,
            meta: false,
        }
    }

    pub fn scroll_up(x: usize, y: usize) -> Self {
        Self {
            kind: MouseKind::ScrollUp,
            x,
            y,
            shift: false,
            ctrl: false,
            meta: false,
        }
    }

    pub fn scroll_down(x: usize, y: usize) -> Self {
        Self {
            kind: MouseKind::ScrollDown,
            x,
            y,
            shift: false,
            ctrl: false,
            meta: false,
        }
    }
}

/// Parse an SGR 1006 mouse sequence (`ESC [ < Cb ; Cx ; Cy M|m`) into a 0-based [`Mouse`].
pub(crate) fn parse_sgr_mouse(sequence: &str) -> Option<Mouse> {
    let body = sequence.strip_prefix("\x1b[<")?;
    let (params, release) = if let Some(rest) = body.strip_suffix('M') {
        (rest, false)
    } else if let Some(rest) = body.strip_suffix('m') {
        (rest, true)
    } else {
        return None;
    };

    let mut parts = params.split(';');
    let code: u16 = parts.next()?.parse().ok()?;
    let col_1based: usize = parts.next()?.parse().ok()?;
    let row_1based: usize = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }

    let shift = (code & 4) != 0;
    let meta = (code & 8) != 0;
    let ctrl = (code & 16) != 0;
    let motion = (code & 32) != 0;
    let wheel = (code & 64) != 0;
    let low = code & 3;

    let kind = if wheel {
        match low {
            0 => MouseKind::ScrollUp,
            1 => MouseKind::ScrollDown,
            2 => MouseKind::ScrollLeft,
            _ => MouseKind::ScrollRight,
        }
    } else if motion {
        match low {
            0 => MouseKind::Drag(MouseButton::Left),
            1 => MouseKind::Drag(MouseButton::Middle),
            2 => MouseKind::Drag(MouseButton::Right),
            _ => MouseKind::Moved,
        }
    } else {
        let button = match low {
            0 => MouseButton::Left,
            1 => MouseButton::Middle,
            2 => MouseButton::Right,
            _ => return None,
        };
        if release {
            MouseKind::Up(button)
        } else {
            MouseKind::Down(button)
        }
    };

    Some(Mouse {
        kind,
        x: col_1based.saturating_sub(1),
        y: row_1based.saturating_sub(1),
        shift,
        ctrl,
        meta,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        input::{DecodedEvent, Input, decode_event, decode_event_with_mouse, use_mouse},
        output::Options,
        prelude::*,
        runtime::Renderer,
    };
    use std::{cell::RefCell, io, rc::Rc};

    #[test]
    fn parses_sgr_clicks_drags_wheel_and_modifiers() {
        assert_eq!(
            parse_sgr_mouse("\x1b[<0;12;5M"),
            Some(Mouse::down(MouseButton::Left, 11, 4))
        );
        assert_eq!(
            parse_sgr_mouse("\x1b[<0;12;5m"),
            Some(Mouse::up(MouseButton::Left, 11, 4))
        );
        assert_eq!(
            parse_sgr_mouse("\x1b[<2;1;1M"),
            Some(Mouse::down(MouseButton::Right, 0, 0))
        );
        assert_eq!(
            parse_sgr_mouse("\x1b[<1;3;7m"),
            Some(Mouse::up(MouseButton::Middle, 2, 6))
        );
        assert_eq!(
            parse_sgr_mouse("\x1b[<64;20;10M"),
            Some(Mouse::scroll_up(19, 9))
        );
        assert_eq!(
            parse_sgr_mouse("\x1b[<65;20;10M"),
            Some(Mouse::scroll_down(19, 9))
        );
        assert_eq!(
            parse_sgr_mouse("\x1b[<32;8;4M"),
            Some(Mouse {
                kind: MouseKind::Drag(MouseButton::Left),
                x: 7,
                y: 3,
                shift: false,
                ctrl: false,
                meta: false,
            })
        );
        assert_eq!(
            parse_sgr_mouse("\x1b[<35;8;4M"),
            Some(Mouse {
                kind: MouseKind::Moved,
                x: 7,
                y: 3,
                shift: false,
                ctrl: false,
                meta: false,
            })
        );
        assert_eq!(
            parse_sgr_mouse("\x1b[<28;2;3M"),
            Some(Mouse {
                kind: MouseKind::Down(MouseButton::Left),
                x: 1,
                y: 2,
                shift: true,
                ctrl: true,
                meta: true,
            })
        );
        assert_eq!(parse_sgr_mouse("\x1b[<0;12;5;9M"), None);
        assert_eq!(parse_sgr_mouse("\x1b[A"), None);
    }

    #[test]
    fn use_mouse_captures_hit_tests_and_restores() -> io::Result<()> {
        let log: Rc<RefCell<Vec<String>>> = Rc::default();

        fn app(log: Rc<RefCell<Vec<String>>>) -> Element {
            let button = use_box_ref();
            use_mouse(true, move |mouse| {
                let hit = button.contains(mouse.x, mouse.y);
                log.borrow_mut().push(format!(
                    "{:?}@{},{} hit={hit}",
                    mouse.kind, mouse.x, mouse.y
                ));
            });
            rsx! {
                column { padding_left: 4, padding_top: 2,
                    row { box_ref: button, width: 10, height: 1,
                        text { "Click Me" }
                    }
                }
            }
        }

        let mut out = Vec::new();
        let mut view = Renderer::mount(
            VirtualDom::new_with_props(app, log.clone()),
            &mut out,
            Options {
                columns: 40,
                rows: 10,
                interactive: true,
                stdout_is_tty: true,
                ..Options::default()
            },
        )?;

        view.input(Input::Mouse(Mouse::down(MouseButton::Left, 6, 2)))?;
        view.input(Input::Mouse(Mouse::down(MouseButton::Left, 1, 0)))?;
        view.unmount()?;

        let full_out = String::from_utf8_lossy(&out);
        let enable_pos = full_out.find("\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1006h");
        let disable_pos = full_out.find("\x1b[?1006l\x1b[?1003l\x1b[?1002l\x1b[?1000l");
        assert!(
            matches!((enable_pos, disable_pos), (Some(a), Some(b)) if a < b),
            "mouse capture should enable on mount and disable on unmount:\n{full_out:?}"
        );
        assert_eq!(
            log.borrow().as_slice(),
            ["Down(Left)@6,2 hit=true", "Down(Left)@1,0 hit=false",]
        );
        assert_eq!(
            decode_event(crate::input::parser::RawEvent::Sequence(
                "\x1b[<0;7;3M".into()
            )),
            DecodedEvent::Discarded
        );
        assert_eq!(
            decode_event_with_mouse(
                crate::input::parser::RawEvent::Sequence("\x1b[<0;7;3M".into()),
                true
            ),
            DecodedEvent::Input(Input::Mouse(Mouse::down(MouseButton::Left, 6, 2)))
        );
        Ok(())
    }
}
