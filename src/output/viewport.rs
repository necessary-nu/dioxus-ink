use super::{Options, Output};
use crate::{
    ansi::move_to,
    tree::{NodeId, TerminalTree},
};
use std::{
    fmt::Write as _,
    io::{self, Write},
};

const HOME_AND_ERASE_DOWN: &str = "\x1b[1;1H\x1b[J";

#[derive(Debug, Default)]
pub(super) struct Viewport {
    pub(super) last_columns: usize,
    pub(super) last_rows: usize,
    pub(super) trailing_newline: bool,
    pub(super) displayed_cursor: Option<(usize, usize)>,
    pub(super) has_rendered_static: bool,
    pub(super) static_group: Option<NodeId>,
    pub(super) unmounting: bool,
}

// [spec:dtui:req:ink.host.viewport]
impl Viewport {
    pub(super) fn new(columns: usize, rows: usize) -> Self {
        Self {
            last_columns: columns,
            last_rows: rows,
            ..Self::default()
        }
    }

    pub(super) fn effective_rows(options: Options) -> usize {
        if options.stdout_is_tty {
            options.rows
        } else {
            24
        }
    }

    pub(super) fn is_fullscreen(options: Options, output_height: usize) -> bool {
        options.stdout_is_tty && output_height >= Self::effective_rows(options)
    }

    pub(super) fn should_clear_terminal(
        &self,
        options: Options,
        previous_output_height: usize,
        next_output_height: usize,
    ) -> bool {
        if !options.stdout_is_tty {
            return false;
        }
        let viewport_rows = Self::effective_rows(options);
        let was_fullscreen = previous_output_height >= viewport_rows;
        let is_fullscreen = next_output_height >= viewport_rows;
        if cfg!(windows) && (was_fullscreen || is_fullscreen) {
            return true;
        }
        let had_previous_frame = previous_output_height > 0;
        let was_overflowing = previous_output_height > viewport_rows;
        let is_overflowing = next_output_height > viewport_rows;
        let is_leaving_fullscreen = was_fullscreen && next_output_height < viewport_rows;
        let is_viewport_shrinking = viewport_rows < self.last_rows;
        let should_clear_on_unmount = self.unmounting && was_fullscreen;
        was_overflowing
            || (is_overflowing && had_previous_frame)
            || is_leaving_fullscreen
            || (is_viewport_shrinking && was_fullscreen)
            || should_clear_on_unmount
    }

    pub(super) fn should_clear_on_resize(&self, columns: usize, rows: usize) -> bool {
        columns < self.last_columns || (rows < self.last_rows && self.displayed_cursor.is_some())
    }

    pub(super) fn sync_static_group(
        &mut self,
        tree: &TerminalTree,
        pending: &[(NodeId, &[NodeId])],
        history: &mut String,
    ) {
        let replaced = self.static_group.is_some_and(|id| {
            tree.get(id).is_none() || pending.first().is_some_and(|&(next, _)| next != id)
        });
        if replaced {
            history.clear();
            self.has_rendered_static = false;
            self.static_group = None;
        }
        if let Some(&(id, _)) = pending.first() {
            self.static_group = Some(id);
        }
    }
}

// [spec:dtui:req:ink.host.viewport]
impl<W: Write> Output<W> {
    pub(super) fn valid_cursor(
        &self,
        cursor: Option<(usize, usize)>,
        line_count: usize,
    ) -> Option<(usize, usize)> {
        cursor.filter(|&(x, y)| {
            self.options.stdout_is_tty && x < self.options.columns && y < line_count
        })
    }

    pub(super) fn erase_viewport_frame(&self, out: &mut String) {
        if let Some((_, y)) = self.viewport.displayed_cursor {
            // Locate the frame's top relative to the cursor so height shrink never overshoots into scrollback.
            let bottom_line = self
                .live
                .len()
                .saturating_sub(1)
                .saturating_add(usize::from(self.viewport.trailing_newline));
            let rows_below_top = y.min(bottom_line);
            if self.options.stdout_is_tty {
                out.push_str("\x1b[?25l");
            }
            if rows_below_top > 0 {
                write!(out, "\x1b[{rows_below_top}A").unwrap();
            }
            out.push_str("\x1b[1G\x1b[J");
            return;
        }
        if self.live.is_empty() {
            if self.viewport.trailing_newline {
                out.push_str("\x1b[1A\x1b[2K\r");
            }
            return;
        }
        let last_visible = self.live.len() - 1;
        if self.cursor_row > last_visible {
            write!(out, "\x1b[{}A", self.cursor_row - last_visible).unwrap();
        } else if self.cursor_row < last_visible {
            write!(out, "\x1b[{}B", last_visible - self.cursor_row).unwrap();
        }
        for i in 0..self.live.len() {
            if i > 0 {
                out.push_str("\x1b[1A");
            }
            out.push_str("\x1b[2K");
        }
        out.push('\r');
    }

    pub(super) fn present_full_clear(
        &mut self,
        lines: Vec<String>,
        cursor: Option<(usize, usize)>,
        permanent: &str,
    ) -> io::Result<()> {
        let graphics = std::mem::take(&mut self.pending_graphics);
        let viewport_rows = Viewport::effective_rows(self.options);
        let previous_viewport_rows = self.viewport.last_rows;
        let previous_output_height = self.live.len();
        let previous_cursor = self.viewport.displayed_cursor;
        let is_fullscreen = Viewport::is_fullscreen(self.options, lines.len());
        let next_trailing_newline = !is_fullscreen;
        self.viewport.last_rows = viewport_rows;
        self.viewport.last_columns = self.options.columns;
        if !permanent.is_empty() {
            self.viewport.has_rendered_static = true;
            if self.options.alternate_screen {
                self.history.push_str(permanent);
            }
        }
        let mut out = String::new();
        self.emit_graphics_before_redraw(&mut out, &graphics);
        self.last_graphics.clear();
        if self.options.alternate_screen {
            // Alternate screen has no scrollback, so replay accumulated permanent items after clearing.
            out.push_str(HOME_AND_ERASE_DOWN);
            out.push_str(&self.history);
        } else if previous_output_height >= viewport_rows {
            if !cfg!(windows)
                && viewport_rows < previous_viewport_rows
                && let Some((_, y)) = previous_cursor
            {
                if y > 0 {
                    write!(out, "\x1b[{y}A").unwrap();
                }
                out.push_str("\x1b[1G\x1b[J");
            } else {
                out.push_str(HOME_AND_ERASE_DOWN);
            }
            out.push_str(permanent);
        } else {
            self.erase(&mut out);
            out.push_str(permanent);
        }
        out.push_str(&lines.join("\r\n"));
        if next_trailing_newline {
            out.push_str("\r\n");
        }
        let bottom_row = if lines.is_empty() {
            usize::from(next_trailing_newline)
        } else if next_trailing_newline {
            lines.len()
        } else {
            lines.len() - 1
        };
        let active_cursor = self.valid_cursor(cursor, lines.len());
        if active_cursor.is_none() && previous_cursor.is_some() && self.options.stdout_is_tty {
            out.push_str("\x1b[?25l");
        }
        let prev_cursor_row = self.cursor_row;
        self.cursor_row = bottom_row;
        self.emit_graphics_after_redraw(&mut out, &graphics, true);
        self.cursor_row = prev_cursor_row;
        let next_cursor_row = if let Some((x, y)) = active_cursor {
            move_to(&mut out, bottom_row, y, x);
            out.push_str("\x1b[?25h");
            y
        } else {
            bottom_row
        };
        self.synchronized(|output| output.writer.write_all(out.as_bytes()))?;
        self.live = lines;
        self.cursor = cursor;
        self.cursor_row = next_cursor_row;
        self.viewport.trailing_newline = next_trailing_newline;
        self.viewport.displayed_cursor = active_cursor;
        Ok(())
    }

    pub(super) fn return_cursor_to_bottom(&self, out: &mut String) {
        if self.viewport.displayed_cursor.is_none() || self.live.is_empty() {
            return;
        }
        let bottom = if self.viewport.trailing_newline {
            self.live.len()
        } else {
            self.live.len() - 1
        };
        if self.cursor_row < bottom {
            move_to(out, self.cursor_row, bottom, 0);
        } else {
            out.push('\r');
        }
    }

    pub(crate) fn begin_unmount(&mut self) {
        self.viewport.unmounting = true;
    }

    pub(crate) fn needs_unmount_render(&self) -> bool {
        self.options.interactive
            && !self.options.debug
            && !self.options.screen_reader
            && self.options.stdout_is_tty
            && !self.viewport.has_rendered_static
            && self.live.len() >= Viewport::effective_rows(self.options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    fn options(rows: usize, alternate_screen: bool, incremental: bool) -> Options {
        Options {
            columns: 20,
            rows,
            interactive: true,
            stdout_is_tty: true,
            alternate_screen,
            incremental,
            screen_reader: false,
            max_fps: 1000,
            ..Options::default()
        }
    }

    fn lines_of(prefix: &str, count: usize) -> Vec<String> {
        (0..count).map(|i| format!("{prefix}{i}")).collect()
    }

    // [spec:dtui:req:ink.host.viewport/test]
    #[test]
    fn viewport_transitions_match_ink() -> Result<(), String> {
        struct Trace {
            incremental: bool,
            inline: [String; 5],
            alternate: [String; 3],
        }

        fn record(out: &mut Output<Vec<u8>>, action: impl FnOnce(&mut Output<Vec<u8>>)) -> String {
            let start = out.writer.len();
            action(out);
            String::from_utf8(out.writer[start..].to_vec()).unwrap()
        }

        fn capture_steps(out: &mut Output<Vec<u8>>, steps: &[(&str, usize, &str)]) -> Vec<String> {
            steps
                .iter()
                .map(|&(prefix, count, permanent)| {
                    record(out, |o| {
                        o.present(lines_of(prefix, count), None, permanent).unwrap();
                    })
                })
                .collect()
        }

        fn capture(incremental: bool) -> Trace {
            let mut out = Output::new(Vec::new(), options(4, false, incremental)).unwrap();
            out.writer.clear();
            let mut inline = capture_steps(
                &mut out,
                &[
                    ("E", 4, ""),
                    ("U", 4, ""),
                    ("O", 6, "st0\r\n"),
                    ("S", 2, ""),
                ],
            );
            out.present(lines_of("C", 4), Some((1, 1)), "").unwrap();
            inline.push(record(&mut out, |o| o.resize(20, 3).unwrap()));

            let mut alt = Output::new(Vec::new(), options(4, true, incremental)).unwrap();
            alt.present(lines_of("A", 2), Some((1, 0)), "st0\r\n")
                .unwrap();
            let mut alternate = capture_steps(&mut alt, &[("O", 6, "st1\r\n"), ("S", 2, "")]);
            alt.present(lines_of("R", 3), None, "").unwrap();
            alternate.push(record(&mut alt, |o| {
                o.resize(20, 3).unwrap();
                o.present(lines_of("R", 3), None, "").unwrap();
            }));

            Trace {
                incremental,
                inline: inline.try_into().unwrap(),
                alternate: alternate.try_into().unwrap(),
            }
        }

        fn verify(
            Trace {
                incremental,
                inline,
                alternate,
            }: Trace,
        ) -> Result<(), String> {
            let [exact, exact_update, overflow, shrink, resize_shrink] = inline;
            let [alt_overflow, alt_shrink, alt_resize] = alternate;
            let checks = [
                (
                    !exact.contains(HOME_AND_ERASE_DOWN) && !exact.contains("E3\r\n"),
                    "exact height frame had clear or newline",
                    exact.as_str(),
                ),
                (
                    !exact_update.contains(HOME_AND_ERASE_DOWN)
                        && !exact_update.contains("\x1b[2J")
                        && !exact_update.contains("\x1b[3J")
                        && !exact_update.contains("U3\r\n")
                        && (exact_update.contains("\x1b[K") == incremental),
                    "exact update used wrong clear",
                    exact_update.as_str(),
                ),
                (
                    overflow.contains(HOME_AND_ERASE_DOWN)
                        && overflow.matches("st0").count() == 1
                        && !overflow.contains("O5\r\n"),
                    "overflow transition failed",
                    overflow.as_str(),
                ),
                (
                    shrink.contains(HOME_AND_ERASE_DOWN)
                        && !shrink.contains("st0")
                        && shrink.contains("S1\r\n"),
                    "shrink duplicated static or lacked newline",
                    shrink.as_str(),
                ),
                (
                    resize_shrink == "\x1b[?25l\x1b[1A\x1b[1G\x1b[J",
                    "height shrink with cursor used wrong erase",
                    resize_shrink.as_str(),
                ),
                (
                    alt_overflow.contains("\x1b[1;1H\x1b[Jst0\r\nst1\r\nO0")
                        && alt_overflow.contains("\x1b[?25l"),
                    "alternate overflow did not replay history or hide cursor",
                    alt_overflow.as_str(),
                ),
                (
                    alt_shrink.contains("\x1b[1;1H\x1b[Jst0\r\nst1\r\nS0\r\nS1\r\n"),
                    "alternate shrink did not replay history",
                    alt_shrink.as_str(),
                ),
                (
                    alt_resize.contains("\x1b[1;1H\x1b[Jst0\r\nst1\r\nR0\r\nR1\r\nR2")
                        && !alt_resize.contains("R2\r\n"),
                    "alternate resize shrink did not replay history at exact height",
                    alt_resize.as_str(),
                ),
            ];
            for (ok, label, sample) in checks {
                if !ok {
                    return Err(format!("incremental={incremental} {label}: {sample:?}"));
                }
            }
            Ok(())
        }

        verify(capture(false))?;
        verify(capture(true))
    }

    #[test]
    fn unmount_clears_fullscreen_without_extra_newline() {
        fn tall() -> Element {
            rsx! {
                column {
                    for i in 0..4 {
                        text { key: "{i}", "row{i}" }
                    }
                }
            }
        }
        let mut bytes = Vec::new();
        let renderer =
            Renderer::mount(VirtualDom::new(tall), &mut bytes, options(4, false, false)).unwrap();
        renderer.unmount().unwrap();
        let output = String::from_utf8(bytes).unwrap();
        let (_, teardown) = output.split_once("\x1b[?2026l").unwrap();
        assert!(teardown.contains(HOME_AND_ERASE_DOWN));
        assert!(!teardown.contains("row3\r\n"));
        assert!(teardown.ends_with("\x1b[?25h"));
    }

    #[test]
    fn non_tty_interactive_skips_full_clear() {
        let mut opts = options(4, false, false);
        opts.stdout_is_tty = false;
        let mut out = Output::new(Vec::new(), opts).unwrap();
        out.present(lines_of("N", 5), None, "").unwrap();
        let first = String::from_utf8(std::mem::take(&mut out.writer)).unwrap();
        out.present(lines_of("S", 2), None, "").unwrap();
        let second = String::from_utf8(std::mem::take(&mut out.writer)).unwrap();
        assert_eq!(first, "N0\r\nN1\r\nN2\r\nN3\r\nN4\r\n");
        assert!(!second.contains(HOME_AND_ERASE_DOWN));
        assert!(second.ends_with("S0\r\nS1\r\n"));
    }
}
