use crate::{Frame, Metrics, ansi::Depth};

const BASE64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encode `text` as an OSC 52 clipboard write sequence (`ESC ] 52 ; c ; <base64> BEL`).
pub fn osc52_copy(text: &str) -> String {
    let encoded = base64_encode(text.as_bytes());
    format!("\x1b]52;c;{encoded}\x07")
}

pub(crate) fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(BASE64_TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(BASE64_TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            BASE64_TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            BASE64_TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Linear reading-order text selection in 0-based terminal viewport coordinates `(x, y)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextSelection {
    pub anchor: (usize, usize),
    pub focus: (usize, usize),
    pub bounds: Option<Metrics>,
}

impl TextSelection {
    pub fn new(anchor: (usize, usize), focus: (usize, usize)) -> Self {
        Self {
            anchor,
            focus,
            bounds: None,
        }
    }

    pub fn with_bounds(mut self, bounds: Metrics) -> Self {
        self.bounds = Some(bounds);
        self
    }

    /// Endpoints ordered top-to-bottom, then left-to-right.
    pub fn normalized(&self) -> ((usize, usize), (usize, usize)) {
        if (self.anchor.1, self.anchor.0) <= (self.focus.1, self.focus.0) {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }

    /// Inclusive column range `(start_x, end_x)` selected on `y`, clamped to `row_width` and `bounds`.
    pub fn row_range(&self, y: usize, row_width: usize) -> Option<(usize, usize)> {
        if row_width == 0 {
            return None;
        }
        let (start, end) = self.normalized();
        if y < start.1 || y > end.1 {
            return None;
        }
        let (min_x, max_x) = match self.bounds {
            Some(b) => {
                if b.width == 0 || b.height == 0 {
                    return None;
                }
                let left = b.x.max(0) as usize;
                let right = b.x.saturating_add(b.width as i32).max(0) as usize;
                let top = b.y.max(0) as usize;
                let bottom = b.y.saturating_add(b.height as i32).max(0) as usize;
                if y < top || y >= bottom {
                    return None;
                }
                (left, right.min(row_width))
            }
            None => (0, row_width),
        };
        if min_x >= max_x {
            return None;
        }
        let raw_start = if y == start.1 { start.0 } else { min_x };
        let raw_end = if y == end.1 {
            end.0
        } else {
            max_x.saturating_sub(1)
        };
        let col_start = raw_start.max(min_x);
        let col_end = raw_end.min(max_x.saturating_sub(1));
        (col_start <= col_end).then_some((col_start, col_end))
    }

    pub fn contains(&self, x: usize, y: usize) -> bool {
        self.row_range(y, usize::MAX)
            .is_some_and(|(start, end)| x >= start && x <= end)
    }
}

/// Visual highlight applied to cells inside an active [`TextSelection`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectionStyle {
    pub color: Option<String>,
    pub background: Option<String>,
}

impl SelectionStyle {
    pub fn colors(background: impl Into<String>, color: Option<String>) -> Self {
        Self {
            color,
            background: Some(background.into()),
        }
    }
}

fn expand_wide_range(
    is_continuation: impl Fn(usize) -> bool,
    row_len: usize,
    start: usize,
    end: usize,
) -> (usize, usize) {
    let mut s = start;
    if s > 0 && s < row_len && is_continuation(s) {
        s -= 1;
    }
    let mut e = end;
    if e + 1 < row_len && is_continuation(e + 1) {
        e += 1;
    }
    (s, e)
}

pub(crate) fn extract_cells_text(rows: &[Vec<String>], selection: TextSelection) -> String {
    let mut lines = Vec::new();
    for (y, row) in rows.iter().enumerate() {
        let Some((start, end)) = selection.row_range(y, row.len()) else {
            continue;
        };
        let (start, end) = expand_wide_range(|x| row[x].is_empty(), row.len(), start, end);
        let mut line = String::new();
        for cell in &row[start..=end] {
            line.push_str(cell);
        }
        lines.push(line.trim_end_matches(' ').to_owned());
    }
    lines.join("\n")
}

impl Frame {
    /// Extract plain UTF-8 text covered by `selection`, trimming trailing row padding.
    pub fn extract_text(&self, selection: TextSelection) -> String {
        let mut lines = Vec::new();
        for (y, row) in self.rows.iter().enumerate() {
            let Some((start, end)) = selection.row_range(y, row.len()) else {
                continue;
            };
            let (start, end) =
                expand_wide_range(|x| row[x].symbol.is_empty(), row.len(), start, end);
            let mut line = String::new();
            for cell in &row[start..=end] {
                line.push_str(&cell.symbol);
            }
            lines.push(line.trim_end_matches(' ').to_owned());
        }
        lines.join("\n")
    }

    pub(crate) fn apply_selection(
        &mut self,
        selection: TextSelection,
        style: &SelectionStyle,
        depth: Depth,
    ) {
        if depth == Depth::Plain {
            return;
        }
        let resolved_bg = style.background.as_deref().and_then(|c| depth.resolve(c));
        let resolved_fg = style.color.as_deref().and_then(|c| depth.resolve(c));
        let use_inverse = resolved_bg.is_none() && resolved_fg.is_none();
        for (y, row) in self.rows.iter_mut().enumerate() {
            let Some((start, end)) = selection.row_range(y, row.len()) else {
                continue;
            };
            let (start, end) =
                expand_wide_range(|x| row[x].symbol.is_empty(), row.len(), start, end);
            for cell in &mut row[start..=end] {
                if use_inverse {
                    cell.style.inverse = !cell.style.inverse;
                } else {
                    if let Some(bg) = &resolved_bg {
                        cell.style.background = Some(bg.clone());
                    }
                    if let Some(fg) = &resolved_fg {
                        cell.style.color = Some(fg.clone());
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        input::{Input, Mouse, MouseButton, MouseKind, use_mouse},
        output::Options,
        prelude::*,
        runtime::Renderer,
    };
    use std::{cell::RefCell, io, rc::Rc};

    #[test]
    fn encodes_osc52_base64_for_all_padding_lengths() {
        assert_eq!(osc52_copy(""), "\x1b]52;c;\x07");
        assert_eq!(osc52_copy("f"), "\x1b]52;c;Zg==\x07");
        assert_eq!(osc52_copy("fo"), "\x1b]52;c;Zm8=\x07");
        assert_eq!(osc52_copy("foo"), "\x1b]52;c;Zm9v\x07");
        assert_eq!(osc52_copy("hello world"), "\x1b]52;c;aGVsbG8gd29ybGQ=\x07");
    }

    #[test]
    fn selection_normalizes_clamps_bounds_and_extracts_multiline() {
        let rows: Vec<Vec<String>> = vec![
            "  alpha beta  ".chars().map(|c| c.to_string()).collect(),
            "  gamma delta ".chars().map(|c| c.to_string()).collect(),
            "  epsilon     ".chars().map(|c| c.to_string()).collect(),
        ];
        let bounds = Metrics {
            x: 2,
            y: 0,
            width: 11,
            height: 3,
            client_width: 11,
            client_height: 3,
        };
        let forward = TextSelection::new((4, 0), (5, 2)).with_bounds(bounds);
        let reverse = TextSelection::new((5, 2), (4, 0)).with_bounds(bounds);
        assert_eq!(forward.normalized(), reverse.normalized());
        assert_eq!(
            extract_cells_text(&rows, forward),
            "pha beta\ngamma delta\nepsi"
        );
        assert!(forward.contains(4, 0));
        assert!(!forward.contains(1, 1));

        let mut frame = Frame {
            rows: rows
                .iter()
                .map(|r| {
                    r.iter()
                        .map(|s| crate::Cell {
                            symbol: s.clone(),
                            style: crate::TextStyle::default(),
                        })
                        .collect()
                })
                .collect(),
            ..Default::default()
        };
        assert_eq!(frame.extract_text(forward), "pha beta\ngamma delta\nepsi");
        frame.apply_selection(
            forward,
            &SelectionStyle::colors("#3a4185", Some("#f1f2f8".into())),
            Depth::TrueColor,
        );
        assert_eq!(
            frame.rows[0][4].style.background.as_deref(),
            Some("#3a4185")
        );
        assert_eq!(frame.rows[0][4].style.color.as_deref(), Some("#f1f2f8"));
        assert_eq!(frame.rows[1][1].style.background, None);
    }

    #[test]
    fn app_selection_highlights_frame_and_copies_via_osc52() -> io::Result<()> {
        let copied: Rc<RefCell<String>> = Rc::default();

        fn app(copied: Rc<RefCell<String>>) -> Element {
            let host = use_app();
            use_hook(move || {
                host.set_selection_style(SelectionStyle::colors("#3a4185", Some("#f1f2f8".into())));
            });
            use_mouse(true, move |mouse| match mouse.kind {
                MouseKind::Down(MouseButton::Left) => {
                    host.set_selection(Some(TextSelection::new(
                        (mouse.x, mouse.y),
                        (mouse.x, mouse.y),
                    )));
                }
                MouseKind::Drag(MouseButton::Left) => {
                    if let Some(prev) = host.selection() {
                        host.set_selection(Some(TextSelection::new(
                            prev.anchor,
                            (mouse.x, mouse.y),
                        )));
                    }
                }
                MouseKind::Up(MouseButton::Left) => {
                    if let Some(text) = host.selected_text() {
                        *copied.borrow_mut() = text.clone();
                        host.copy_to_clipboard(&text);
                    }
                }
                _ => {}
            });
            rsx! {
                column {
                    text { "hello bokstav" }
                    text { "second line" }
                }
            }
        }

        let mut out = Vec::new();
        let mut view = Renderer::mount(
            VirtualDom::new_with_props(app, copied.clone()),
            &mut out,
            Options {
                columns: 30,
                rows: 6,
                interactive: true,
                stdout_is_tty: true,
                max_fps: 0,
                ..Options::default()
            },
        )?;

        view.input(Input::Mouse(Mouse::down(MouseButton::Left, 6, 0)))?;
        view.input(Input::Mouse(Mouse {
            kind: MouseKind::Drag(MouseButton::Left),
            x: 12,
            y: 0,
            shift: false,
            ctrl: false,
            meta: false,
        }))?;
        if Depth::detect(Depth::TrueColor) != Depth::Plain {
            assert_eq!(
                view.frame.rows[0][6].style.background.as_deref(),
                Some("#3a4185")
            );
            assert_eq!(view.frame.rows[0][0].style.background, None);
        }
        view.input(Input::Mouse(Mouse::up(MouseButton::Left, 12, 0)))?;
        view.unmount()?;

        assert_eq!(*copied.borrow(), "bokstav");
        let raw = String::from_utf8(out).unwrap();
        assert!(
            raw.contains(&osc52_copy("bokstav")),
            "expected OSC 52 sequence in output"
        );
        if Depth::detect(Depth::TrueColor) == Depth::TrueColor {
            assert!(
                raw.contains("48;2;58;65;133"),
                "expected #3a4185 selection highlight in output"
            );
        }
        Ok(())
    }
}
