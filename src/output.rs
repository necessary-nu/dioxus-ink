use crate::{
    Frame,
    ansi::{Depth, move_to},
    input::{KittyFlags, KittyKeyboardMode},
    layout::Target,
    tree::{NodeId, TerminalTree},
};
use std::{
    collections::{HashMap, VecDeque},
    io::{self, Write},
    time::Duration,
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub columns: usize,
    pub rows: usize,
    pub interactive: bool,
    /// Custom interactive writers are treated as terminals unless explicitly marked as pipes.
    /// The built-in host detects stdout independently of the interactive override.
    pub stdout_is_tty: bool,
    pub alternate_screen: bool,
    pub debug: bool,
    pub incremental: bool,
    pub concurrent: bool,
    /// Defaults to whether `INK_SCREEN_READER` is exactly `true` when options are created.
    pub screen_reader: bool,
    pub kitty_keyboard: bool,
    /// Ignored unless `kitty_keyboard` is true.
    pub kitty_mode: KittyKeyboardMode,
    /// A flag selection alone does not enable the keyboard protocol.
    pub kitty_flags: KittyFlags,
    pub graphics: crate::GraphicsProtocol,
    pub exit_on_ctrl_c: bool,
    pub patch_console: bool,
    pub max_fps: u32,
    pub on_render: Option<fn(std::time::Duration)>,
}

impl Default for Options {
    // [spec:dtui:req:ink.access.mode]
    fn default() -> Self {
        Self {
            columns: 80,
            rows: 24,
            interactive: false,
            stdout_is_tty: true,
            alternate_screen: false,
            debug: false,
            incremental: false,
            concurrent: false,
            screen_reader: std::env::var("INK_SCREEN_READER").as_deref() == Ok("true"),
            kitty_keyboard: false,
            kitty_mode: KittyKeyboardMode::default(),
            kitty_flags: KittyFlags::default(),
            graphics: crate::GraphicsProtocol::Auto,
            exit_on_ctrl_c: true,
            patch_console: true,
            max_fps: 30,
            on_render: None,
        }
    }
}

impl Options {
    /// Select Ink's output defaults for a custom writer. Setting `interactive`
    /// afterwards overrides CI and TTY detection without changing the writer's capabilities.
    // [spec:dtui:req:ink.host.mode]
    pub fn for_output(stdout_is_tty: bool) -> Self {
        let ci = ["CI", "CONTINUOUS_INTEGRATION"]
            .iter()
            .any(|key| std::env::var_os(key).is_some_and(|value| value != "0" && value != "false"));
        Self {
            interactive: stdout_is_tty && !ci,
            stdout_is_tty,
            ..Self::default()
        }
    }
}

mod clear;
mod debug;
mod graphics;
mod kitty;
mod permanent;
mod reader_live;
mod reader_order;
mod sync;
mod viewport;
mod writers;
pub use permanent::use_static_items;

pub(super) fn clean(s: &str) -> String {
    s.chars()
        .filter(|&c| !c.is_control() || c == '\n' || c == '\t')
        .collect()
}

pub struct Output<W: Write> {
    pub(super) writer: W,
    pub(crate) on_render: Option<Box<dyn FnMut(std::time::Duration)>>,
    pub(crate) options: Options,
    lengths: HashMap<NodeId, usize>,
    pub(super) live: Vec<String>,
    pub(super) cursor_row: usize,
    pub(crate) cursor: Option<(usize, usize)>,
    pub(super) active: bool,
    history: String,
    debug_group: Option<NodeId>,
    pub(super) paste: bool,
    pub(super) mouse: bool,
    pub(crate) selection: Option<(crate::TextSelection, crate::SelectionStyle)>,
    pub(crate) reuse_base_frame: bool,
    pub(crate) base_frame: Option<Frame>,
    pub(super) pending_graphics: Vec<crate::GraphicPlacement>,
    pub(super) last_graphics: Vec<crate::GraphicPlacement>,
    pub(crate) flush_pending: bool,
    pub(super) shutdown_steps: VecDeque<Vec<u8>>,
    pub(super) shutdown_flush_pending: bool,
    pub(super) kitty: kitty::KittyProtocol,
    viewport: viewport::Viewport,
    clear: clear::ClearState,
}

// Frame::lines emits complete styles separated by resets. The suffix must
// reestablish the active one even if its opening escape is in the skipped text.
fn changed_suffix<'a>(old: &str, new: &'a str, columns: usize) -> (usize, &'a str, &'a str) {
    if old.contains("\x1b]") || new.contains("\x1b]") {
        return (0, "", new);
    }
    if old.is_ascii() && new.is_ascii() && !old.contains('\x1b') && !new.contains('\x1b') {
        let common = old
            .bytes()
            .zip(new.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        let column = if common < columns { common } else { 0 };
        return (column, "", &new[column..]);
    }
    let mut offset = 0;
    let mut column = 0;
    let mut style = "";
    while offset < old.len() && offset < new.len() {
        let next = &new[offset..];
        let previous = &old[offset..];
        if next.starts_with("\x1b[") {
            let Some(end) = next.find('m') else { break };
            let code = &next[..=end];
            if !previous.starts_with(code) {
                break;
            }
            style = if code == "\x1b[0m" { "" } else { code };
            offset += code.len();
        } else {
            let glyph = next.graphemes(true).next().unwrap();
            if previous.graphemes(true).next() != Some(glyph) {
                break;
            }
            column += glyph.width();
            offset += glyph.len();
        }
    }
    if column == 0 || column >= columns {
        (0, "", new)
    } else {
        (column, style, &new[offset..])
    }
}

// [spec:dtui:req:output.inline]
impl<W: Write> Output<W> {
    // [spec:dtui:req:ink.host.alternate]
    pub fn new(writer: W, options: Options) -> io::Result<Self> {
        Self::new_for_streams(writer, options, true, Duration::ZERO)
    }

    pub(crate) fn new_for_streams(
        writer: W,
        mut options: Options,
        stdin_is_tty: bool,
        now: Duration,
    ) -> io::Result<Self> {
        options.alternate_screen &= options.interactive && options.stdout_is_tty;
        let mut output = Self {
            writer,
            on_render: None,
            options,
            lengths: HashMap::new(),
            live: vec![],
            cursor_row: 0,
            cursor: None,
            active: true,
            history: String::new(),
            debug_group: None,
            paste: false,
            mouse: false,
            selection: None,
            reuse_base_frame: false,
            base_frame: None,
            pending_graphics: Vec::new(),
            last_graphics: Vec::new(),
            kitty: kitty::KittyProtocol::default(),
            viewport: viewport::Viewport::new(options.columns, options.rows),
            clear: clear::ClearState::default(),
            flush_pending: false,
            shutdown_steps: VecDeque::new(),
            shutdown_flush_pending: false,
        };
        if output.options.interactive {
            if output.options.alternate_screen {
                output.writer.write_all(b"\x1b[?1049h")?;
            }
            if output.options.stdout_is_tty
                && (output.options.alternate_screen
                    || (!output.options.live_reader() && !output.options.debug))
            {
                output.writer.write_all(b"\x1b[?25l")?;
            }
            if output.options.alternate_screen {
                output.writer.write_all(output.history.as_bytes())?;
            }
        }
        output.kitty.init(
            &mut output.writer,
            output.options.kitty_keyboard_options(),
            output.options.interactive,
            stdin_is_tty,
            output.options.stdout_is_tty,
            now,
        )?;
        output.try_flush()?;
        Ok(output)
    }

    // [spec:dtui:req:ink.runtime.recovery]
    pub fn resume(&mut self) -> io::Result<()> {
        if self.active {
            return Ok(());
        }
        self.active = true;
        self.clear.reset();
        self.shutdown_steps.clear();
        self.shutdown_flush_pending = false;
        let mut first_error: Option<io::Error> = None;
        if self.options.interactive {
            if self.options.alternate_screen
                && let Err(error) = self.writer.write_all(b"\x1b[?1049h")
            {
                first_error.get_or_insert(error);
            }
            if self.options.stdout_is_tty
                && (self.options.alternate_screen
                    || (!self.options.live_reader() && !self.options.debug))
                && let Err(error) = self.writer.write_all(b"\x1b[?25l")
            {
                first_error.get_or_insert(error);
            }
            if self.options.alternate_screen
                && !self.options.debug
                && !self.history.is_empty()
                && let Err(error) = self.writer.write_all(self.history.as_bytes())
            {
                first_error.get_or_insert(error);
            }
            if let Err(error) = self.kitty.restore(&mut self.writer) {
                first_error.get_or_insert(error);
            }
        }
        if let Err(error) = self.try_flush() {
            first_error.get_or_insert(error);
        }
        match first_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    // [spec:dtui:req:ink.input.paste]
    pub(crate) fn set_paste(&mut self, enabled: bool) -> io::Result<()> {
        if self.active && self.options.stdout_is_tty && self.paste != enabled {
            self.writer.write_all(if enabled {
                b"\x1b[?2004h"
            } else {
                b"\x1b[?2004l"
            })?;
            self.paste = enabled;
            self.try_flush()?;
        }
        Ok(())
    }

    pub(crate) fn set_mouse(&mut self, enabled: bool) -> io::Result<()> {
        if self.active && self.options.stdout_is_tty && self.mouse != enabled {
            self.writer.write_all(if enabled {
                b"\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1006h"
            } else {
                b"\x1b[?1006l\x1b[?1003l\x1b[?1002l\x1b[?1000l"
            })?;
            self.mouse = enabled;
            self.try_flush()?;
        }
        Ok(())
    }

    pub fn resize(&mut self, columns: usize, rows: usize) -> io::Result<()> {
        if (columns, rows) != (self.options.columns, self.options.rows) {
            self.base_frame = None;
            if self.active {
                if self.options.live_reader() {
                    if columns < self.options.columns {
                        self.clear.reset();
                        self.erase_live()?;
                    }
                    self.viewport.last_columns = columns;
                    self.viewport.last_rows = rows;
                } else if self.options.interactive && !self.options.debug {
                    if self.viewport.should_clear_on_resize(columns, rows) {
                        self.clear.reset();
                        self.erase_live()?;
                        self.viewport.last_columns = columns;
                        self.viewport.last_rows = rows;
                    }
                } else {
                    self.viewport.last_columns = columns;
                    self.viewport.last_rows = rows;
                }
            } else {
                self.viewport.last_columns = columns;
                self.viewport.last_rows = rows;
            }
            self.options.columns = columns;
            self.options.rows = rows;
        }
        Ok(())
    }

    pub(super) fn erase(&mut self, out: &mut String) {
        if self.options.live_reader() {
            self.erase_reader(out);
        } else if self.options.interactive
            && !self.options.debug
            && (!self.live.is_empty() || self.viewport.trailing_newline)
        {
            self.erase_viewport_frame(out);
        }
        self.live.clear();
        self.cursor_row = 0;
        self.viewport.trailing_newline = false;
        self.viewport.displayed_cursor = None;
    }

    pub fn log(&mut self, message: &str) -> io::Result<()> {
        if !self.active {
            return Ok(());
        }
        self.clear.reset();
        self.erase_live()?;
        self.write_log(message)
    }

    pub(crate) fn write_log(&mut self, message: &str) -> io::Result<()> {
        let newline = if self.options.interactive {
            "\r\n"
        } else {
            "\n"
        };
        for line in clean(message).lines() {
            write!(self.writer, "{line}{newline}")?;
        }
        self.try_flush()
    }

    pub(crate) fn has_static_output(&self, tree: &TerminalTree) -> bool {
        !tree
            .pending(&self.lengths, self.options.screen_reader)
            .is_empty()
    }

    // [spec:dtui:req:ink.runtime.frames]
    pub fn draw(
        &mut self,
        tree: &TerminalTree,
        cursor: Option<(usize, usize)>,
    ) -> io::Result<Frame> {
        if !self.active {
            return Err(io::Error::other("output suspended"));
        }
        let start = std::time::Instant::now();
        let opts = self.options;
        let depth = Depth::detect(Depth::TrueColor);
        let styled = opts.interactive || Depth::detect(Depth::Plain) != Depth::Plain;
        let render_lines = |frame: &Frame| {
            if opts.debug {
                frame.string_rows()
            } else {
                frame.lines(styled)
            }
        };
        let reuse = std::mem::take(&mut self.reuse_base_frame);
        let mut frame = if reuse
            && !opts.screen_reader
            && !opts.debug
            && let Some(cached) = &self.base_frame
        {
            cached.clone()
        } else {
            let fresh =
                tree.layout_at_depth(opts.columns, usize::MAX, depth, opts.screen_reader)?;
            if !opts.screen_reader && !opts.debug {
                self.base_frame = Some(fresh.clone());
            }
            fresh
        };
        if let Some((range, style)) = &self.selection {
            frame.apply_selection(*range, style, depth);
        }
        let live = if opts.screen_reader {
            tree.spoken(tree.roots())
        } else {
            render_lines(&frame)
        };
        let pending = tree.pending(&self.lengths, opts.screen_reader);
        let mut permanent = String::new();
        for &(group, ids) in &pending {
            if ids.is_empty() {
                continue;
            }
            let lines = if opts.screen_reader {
                tree.spoken_group(group, ids)
            } else {
                render_lines(&tree.layout_roots(
                    opts.columns,
                    Target::Viewport(usize::MAX, depth),
                    Some((group, ids)),
                ))
            };
            for line in lines {
                permanent.push_str(&line);
                permanent.push_str(if opts.interactive && !opts.live_reader() && !opts.debug {
                    "\r\n"
                } else {
                    "\n"
                });
            }
        }
        let duration = start.elapsed();
        if opts.debug {
            self.debug_frame(tree, &live, &pending, &permanent, duration)?;
            self.live = live;
            self.cursor = cursor;
        } else {
            self.viewport
                .sync_static_group(tree, &pending, &mut self.history);
            self.pending_graphics = frame.graphics.clone();
            self.present(live, cursor, &permanent)?;
            self.report_frame(duration)?;
        }
        tree.commit_items(&mut self.lengths, &pending, opts.screen_reader);
        Ok(frame)
    }

    fn report_frame(&mut self, duration: std::time::Duration) -> io::Result<()> {
        if let Some(callback) = &mut self.on_render {
            callback(duration);
        } else if let Some(callback) = self.options.on_render {
            callback(duration);
        }
        self.try_flush()
    }

    fn present(
        &mut self,
        lines: Vec<String>,
        cursor: Option<(usize, usize)>,
        permanent: &str,
    ) -> io::Result<()> {
        let graphics = std::mem::take(&mut self.pending_graphics);
        if self.options.live_reader() {
            self.synchronized(|output| output.present_reader(lines, permanent))?;
            self.cursor = cursor;
            return Ok(());
        }
        let viewport_rows = viewport::Viewport::effective_rows(self.options);
        let is_fullscreen = viewport::Viewport::is_fullscreen(self.options, lines.len());
        let next_trailing_newline = !lines.is_empty() && !is_fullscreen;
        let active_cursor = self.valid_cursor(cursor, lines.len());
        if self.options.interactive
            && self.viewport.unmounting
            && permanent.is_empty()
            && graphics.is_empty()
            && self.last_graphics.is_empty()
            && self
                .clear
                .matches_unmount(&lines, next_trailing_newline, active_cursor)
        {
            self.cursor = cursor;
            return Ok(());
        }
        self.clear.reset();
        if self.options.interactive
            && self
                .viewport
                .should_clear_terminal(self.options, self.live.len(), lines.len())
        {
            self.pending_graphics = graphics;
            return self.present_full_clear(lines, cursor, permanent);
        }
        let columns_changed = self.viewport.last_columns != self.options.columns;
        self.viewport.last_rows = viewport_rows;
        self.viewport.last_columns = self.options.columns;
        let prev_live = (!permanent.is_empty()).then(|| self.live.clone());
        let prev_cursor_row = self.cursor_row;
        let prev_trailing_newline = self.viewport.trailing_newline;
        let prev_displayed_cursor = self.viewport.displayed_cursor;
        let mut out = String::new();
        let same = self.live == lines
            && self.viewport.trailing_newline == next_trailing_newline
            && self.viewport.displayed_cursor == active_cursor
            && self.last_graphics == graphics;
        let rows_changed = self.live != lines || !permanent.is_empty();
        if self.options.interactive {
            self.emit_graphics_before_redraw(&mut out, &graphics);
        }
        if !permanent.is_empty() {
            self.viewport.has_rendered_static = true;
            self.erase(&mut out);
            out.push_str(permanent);
        }
        if self.options.interactive && (!permanent.is_empty() || !same) {
            self.redraw(&mut out, &lines, cursor, columns_changed);
            self.emit_graphics_after_redraw(&mut out, &graphics, rows_changed);
        }
        if !out.is_empty()
            && let Err(error) = self.synchronized(|output| output.writer.write_all(out.as_bytes()))
        {
            if let Some(live) = prev_live {
                self.live = live;
            }
            self.cursor_row = prev_cursor_row;
            self.viewport.trailing_newline = prev_trailing_newline;
            self.viewport.displayed_cursor = prev_displayed_cursor;
            return Err(error);
        }
        if !permanent.is_empty() && self.options.alternate_screen {
            self.history.push_str(permanent);
        }
        self.live = lines;
        self.cursor = cursor;
        Ok(())
    }

    // [spec:dtui:req:ink.host.incremental]
    fn update_rows(&mut self, out: &mut String, lines: &[String], same_columns: bool) {
        let old_len = self.live.len();
        for i in (lines.len()..old_len).rev() {
            move_to(out, self.cursor_row, i, 0);
            out.push_str("\x1b[2K");
            self.cursor_row = i;
        }
        for (i, line) in lines.iter().enumerate() {
            if self.live.get(i) == Some(line) {
                continue;
            }
            if i >= old_len {
                // Cursor-down clamps at the last screen row. A new row needs a
                // line feed there so the terminal scrolls the earlier rows.
                if i > 0 {
                    move_to(out, self.cursor_row, i - 1, 0);
                    out.push_str("\r\n");
                }
                out.push_str("\x1b[K");
                out.push_str(line);
            } else {
                let (column, style, suffix) = if same_columns && old_len == lines.len() {
                    changed_suffix(&self.live[i], line, self.options.columns)
                } else {
                    (0, "", line.as_str())
                };
                move_to(out, self.cursor_row, i, column);
                out.push_str("\x1b[K");
                out.push_str(style);
                out.push_str(suffix);
            }
            self.cursor_row = i;
        }
    }

    pub(super) fn redraw(
        &mut self,
        out: &mut String,
        lines: &[String],
        cursor: Option<(usize, usize)>,
        columns_changed: bool,
    ) {
        let is_fullscreen = viewport::Viewport::is_fullscreen(self.options, lines.len());
        let next_trailing_newline = !lines.is_empty() && !is_fullscreen;
        let active_cursor = self.valid_cursor(cursor, lines.len());
        if self.options.stdout_is_tty {
            out.push_str("\x1b[?25l");
        }
        let content_changed = self.live != lines
            || self.live.is_empty()
            || self.viewport.trailing_newline != next_trailing_newline;
        if content_changed {
            if self.options.incremental && !self.live.is_empty() {
                let allocated_rows = self.live.len() + usize::from(self.viewport.trailing_newline);
                self.update_rows(out, lines, !columns_changed);
                if next_trailing_newline && !lines.is_empty() && allocated_rows <= lines.len() {
                    move_to(out, self.cursor_row, lines.len() - 1, 0);
                    out.push_str("\r\n");
                    self.cursor_row = lines.len();
                }
            } else {
                self.erase(out);
                out.push_str(&lines.join("\r\n"));
                if next_trailing_newline {
                    out.push_str("\r\n");
                    self.cursor_row = lines.len();
                } else {
                    self.cursor_row = lines.len().saturating_sub(1);
                }
            }
        }
        if let Some((x, y)) = active_cursor {
            move_to(out, self.cursor_row, y, x);
            self.cursor_row = y;
            out.push_str("\x1b[?25h");
        } else if !lines.is_empty() {
            let target = if next_trailing_newline {
                lines.len()
            } else {
                lines.len() - 1
            };
            if self.cursor_row != target {
                move_to(out, self.cursor_row, target, 0);
                self.cursor_row = target;
            }
        }
        self.viewport.trailing_newline = next_trailing_newline;
        self.viewport.displayed_cursor = active_cursor;
    }

    // [spec:dtui:req:ink.runtime.recovery]
    pub fn suspend(&mut self) -> io::Result<()> {
        if !self.options.interactive {
            return Ok(());
        }
        self.clear.reset();
        self.erase_live()?;
        self.finish()
    }

    pub(crate) fn kitty_active(&self) -> bool {
        self.kitty.is_active()
    }

    pub fn finish(&mut self) -> io::Result<()> {
        self.prepare_shutdown();
        self.flush_shutdown()
    }
}

impl<W: Write> Drop for Output<W> {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use std::{io::Write, time::Duration};

    fn progress() -> Element {
        let mut count = use_signal(|| 1);
        use_input(true, move |_| count += 1);
        use_paste(true, move |s| count += s.lines().count() as i32);
        let (width, _) = use_window_size();
        rsx! {
            permanent {
                for n in 0..count() { text { key: "{n}", "job {n}" } }
            }
            text { "live {count}/{width}" }
        }
    }

    fn interactive() -> Options {
        Options {
            interactive: true,
            columns: 20,
            rows: 5,
            screen_reader: false,
            ..Options::default()
        }
    }

    // [spec:dtui:req:ink.host.mode/test]
    #[test]
    fn output_mode_respects_ci_and_explicit_overrides() -> Result<(), String> {
        struct Writes {
            tty: bool,
            setting: Option<bool>,
            output: String,
        }

        fn capture(tty: bool, setting: Option<bool>) -> Writes {
            let mut options = Options::for_output(tty);
            if let Some(interactive) = setting {
                options.interactive = interactive;
            }
            let mut bytes = vec![];
            let mut out = Output::new(&mut bytes, options).unwrap();
            for frame in ["first", "last"] {
                out.present(vec![frame.to_owned()], None, "").unwrap();
            }
            out.finish().unwrap();
            drop(out);
            Writes {
                tty,
                setting,
                output: String::from_utf8(bytes).unwrap(),
            }
        }

        fn verify(
            Writes {
                tty,
                setting,
                output,
            }: Writes,
        ) -> Result<(), String> {
            let ci = ["CI", "CONTINUOUS_INTEGRATION"].iter().any(|key| {
                !matches!(
                    std::env::var(key).as_deref(),
                    Err(std::env::VarError::NotPresent) | Ok("0" | "false")
                )
            });
            let interactive = setting.unwrap_or(tty && !ci);
            if output.contains("first") != interactive
                || !output.contains("last")
                || output.contains("\x1b[?25l") != (interactive && tty)
                || output.contains("\x1b[?25h") != (interactive && tty)
                || (!interactive && output != "last\n")
            {
                return Err(format!(
                    "tty {tty}, setting {setting:?}, CI {ci}, output {output:?}"
                ));
            }
            Ok(())
        }

        for tty in [false, true] {
            for setting in [None, Some(true), Some(false)] {
                verify(capture(tty, setting))?;
            }
        }
        Ok(())
    }

    // [spec:dtui:req:output.inline/test]
    #[test]
    fn inline_updates_keep_scrollback_and_restore_modes() -> Result<(), String> {
        struct Transcript {
            history: String,
            changes: String,
            teardown: String,
        }

        fn capture() -> Transcript {
            let mut bytes = b"history\r\n".to_vec();
            let mut view =
                Renderer::mount(VirtualDom::new(progress), &mut bytes, interactive()).unwrap();
            view.render().unwrap();
            view.input(Input::Key(Key::press(KeyCode::Enter))).unwrap();
            view.resize(12, 4).unwrap();
            view.unmount().unwrap();
            let output = String::from_utf8(bytes).unwrap();
            let (history, body) = output.split_once("live 1/20").unwrap();
            let (changes, teardown) = body.split_once("live 2/12").unwrap();
            Transcript {
                history: history.into(),
                changes: changes.into(),
                teardown: teardown.into(),
            }
        }

        fn check_output(
            Transcript {
                history,
                changes,
                teardown,
            }: Transcript,
        ) -> Result<(), String> {
            if !history.starts_with("history\r\n\x1b[?25l\x1b[?2004h")
                || history.matches("job 0").count() != 1
            {
                return Err(format!("initial output {history:?}"));
            }
            if changes.contains("job 0")
                || changes.matches("job 1").count() != 1
                || !changes.contains("live 2/20")
                || changes.matches("\x1b[2K").count() != 2
                || changes.contains("\x1b[2J")
                || changes.contains("\x1b[3J")
            {
                return Err(format!("unexpected redraw {changes:?}"));
            }
            if !teardown.ends_with("\r\n\x1b[?2026l\x1b[?2004l\x1b[?25h") {
                return Err(format!("incomplete cleanup {teardown:?}"));
            }
            Ok(())
        }
        let transcript = capture();
        check_output(transcript)
    }

    #[test]
    fn pipe_writes_permanent_rows_then_final_frame() {
        let mut bytes = vec![];
        let mut renderer = Renderer::mount(
            VirtualDom::new(progress),
            &mut bytes,
            Options::for_output(false),
        )
        .unwrap();
        renderer
            .input(Input::Key(Key::press(KeyCode::Tab)))
            .unwrap();
        renderer.resize(40, 1).unwrap();
        assert_eq!(renderer.unmount().unwrap(), 0);
        assert_eq!(bytes, b"job 0\njob 1\nlive 2/40\n");
    }

    #[test]
    fn clear_and_suspend_restore_live_and_alternate_history() {
        let mut bytes = vec![];
        let mut opts = interactive();
        opts.alternate_screen = true;
        opts = opts.with_kitty_keyboard(KittyKeyboardOptions::enabled().with_flags(
            KittyFlags::DISAMBIGUATE_ESCAPE_CODES
                | KittyFlags::REPORT_EVENT_TYPES
                | KittyFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES,
        ));
        let mut renderer = Renderer::mount_with_streams(
            VirtualDom::new(progress),
            &mut bytes,
            InputStream::with_raw_mode(io::empty(), |_| Ok(())),
            io::sink(),
            opts,
        )
        .unwrap();
        renderer.clear().unwrap();
        renderer.render().unwrap();
        assert_eq!(renderer.suspend(|| 42).unwrap(), 42);
        drop(renderer);
        let output = String::from_utf8(bytes).unwrap();
        assert_eq!(output.matches("job 0").count(), 2);
        assert_eq!(output.matches("live 1/20").count(), 3);
        for sequence in ["\x1b[?1049h", "\x1b[?1049l", "\x1b[>11u", "\x1b[<u"] {
            assert_eq!(output.matches(sequence).count(), 2);
        }
    }

    // [spec:dtui:req:ink.host.incremental/test]
    #[test]
    fn styled_graphemes_survive_incremental_changes() -> Result<(), String> {
        struct Edit {
            update: String,
            row: usize,
        }
        fn change_rows(prefix: &str) -> Edit {
            let mut out = Output::new(Vec::new(), interactive()).unwrap();
            out.live = vec![
                "fixed".into(),
                format!("\x1b[32m{prefix}long\x1b[0m"),
                "next a".into(),
            ];
            let mut update = String::new();
            out.update_rows(
                &mut update,
                &[
                    "fixed".into(),
                    format!("\x1b[32m{prefix}x\x1b[0m"),
                    "next a\u{301}".into(),
                ],
                true,
            );
            Edit {
                update,
                row: out.cursor_row,
            }
        }
        fn verify(Edit { update, row }: Edit) -> Result<(), String> {
            if row != 2
                || !update.contains("\x1b[6C\x1b[K\x1b[32mx\x1b[0m")
                || !update.ends_with("\x1b[5C\x1b[Ka\u{301}")
                || update.contains("fixed")
            {
                return Err(format!("invalid edit at row {row} {update:?}"));
            }
            Ok(())
        }
        for prefix in ["界 😀 ", "👩‍💻界ab", "plain "] {
            verify(change_rows(prefix))?;
        }
        Ok(())
    }

    #[test]
    fn row_and_cursor_changes_skip_unchanged_text() {
        let mut out = Output::new(
            Vec::new(),
            Options {
                incremental: true,
                ..interactive()
            },
        )
        .unwrap();
        let mut step = |lines: &[&str], cursor| {
            let start = out.writer.len();
            out.present(lines.iter().map(|s| s.to_string()).collect(), cursor, "")
                .unwrap();
            String::from_utf8(out.writer[start..].to_vec()).unwrap()
        };
        step(&["fixed", "old", "tail"], None);
        let shrink = step(&["fixed"], None);
        assert_eq!(shrink.matches("\x1b[2K").count(), 2);
        assert!(!shrink.contains("fixed"));
        let grown = ["fixed", "new"];
        let extend = step(&grown, None);
        assert!(extend.contains("new") && !extend.contains("fixed"));
        let visible = Some((3, 0));
        let cursor = step(&grown, visible);
        assert!(cursor.ends_with("\x1b[3C\x1b[?25h\x1b[?2026l") && !cursor.contains('K'));
        assert!(step(&grown, visible).is_empty());
    }

    #[test]
    fn cursor_incremental_prefix_and_color() {
        fn app() -> Element {
            let mut count = use_signal(|| 0);
            use_cursor(Some((2, 0)));
            use_input(true, move |_| count += 1);
            rsx! {
                column {
                    text { "abcdef{count}" }
                    text { color:"#789abc", bold:true, "fixed" }
                }
            }
        }
        let mut bytes = vec![];
        let opts = Options {
            incremental: true,
            ..interactive()
        };
        let mut renderer = Renderer::mount(VirtualDom::new(app), &mut bytes, opts).unwrap();
        renderer
            .input(Input::Key(Key::press(KeyCode::Down)))
            .unwrap();
        renderer.unmount().unwrap();
        let output = String::from_utf8(bytes).unwrap();
        assert_eq!(output.matches("abcdef").count(), 1);
        let expected_fixed = match Depth::detect(Depth::TrueColor) {
            Depth::Plain => "fixed",
            Depth::Basic => "\x1b[1;37mfixed\x1b[0m",
            Depth::Indexed => "\x1b[1;38;5;103mfixed\x1b[0m",
            Depth::TrueColor => "\x1b[1;38;2;120;154;188mfixed\x1b[0m",
        };
        assert_eq!(output.matches(expected_fixed).count(), 1);
        assert!(output.contains("\x1b[6C\x1b[K1"));
        assert!(output.contains("\x1b[2C\x1b[?25h"));
        assert!(output.contains("\x1b[2B"));
    }

    // [spec:dtui:req:ink.access.mode/test]
    #[test]
    fn reader_mode_controls_the_hook_and_output() -> Result<(), String> {
        struct Observation {
            setting: Option<bool>,
            live: String,
            headless: String,
        }

        fn capture(setting: Option<bool>) -> Observation {
            fn app() -> Element {
                let reader = use_is_screen_reader_enabled();
                rsx! { text { aria_label: "spoken {reader}", "visual {reader}" } }
            }
            let mut options = Options::default();
            if let Some(enabled) = setting {
                options.screen_reader = enabled;
            }
            let mut bytes = vec![];
            Renderer::mount(VirtualDom::new(app), &mut bytes, options)
                .unwrap()
                .unmount()
                .unwrap();
            Observation {
                setting,
                live: String::from_utf8(bytes).unwrap(),
                headless: render_to_string(app, 20),
            }
        }

        fn check_mode(
            Observation {
                setting,
                live,
                headless,
            }: Observation,
        ) -> Result<(), String> {
            let enabled = setting.unwrap_or_else(|| {
                std::env::var_os("INK_SCREEN_READER").as_deref()
                    == Some(std::ffi::OsStr::new("true"))
            });
            let expected = if enabled {
                "spoken true\n"
            } else {
                "visual false\n"
            };
            if live != expected || headless != "visual false" {
                return Err(format!(
                    "setting {setting:?} yielded {live:?} live and {headless:?} headless"
                ));
            }
            Ok(())
        }

        for setting in [None, Some(true), Some(false)] {
            check_mode(capture(setting))?;
        }
        Ok(())
    }

    #[test]
    fn screen_reader_uses_labels_roles_and_state() {
        fn app() -> Element {
            let enabled = use_is_screen_reader_enabled();
            rsx! {
                row { aria_role: "checkbox", aria_state: "checked",
                    text { aria_label: "accept", "✓" }
                    text { aria_hidden: enabled, "decoration" }
                }
            }
        }
        let mut bytes = vec![];
        let opts = Options {
            screen_reader: true,
            ..Options::default()
        };
        Renderer::mount(VirtualDom::new(app), &mut bytes, opts)
            .unwrap()
            .unmount()
            .unwrap();
        assert_eq!(bytes, b"checkbox: (checked) accept\n");
    }

    #[test]
    fn animation_metrics_logs_and_exit_reach_host() {
        fn app() -> Element {
            let app = use_app();
            let width = use_box_metrics("main").unwrap_or_default().width;
            let tick = use_animation(Duration::from_millis(50), true).frame;
            use_paste(true, move |message| {
                app.log(message);
                app.exit(Ok(7));
            });
            rsx! { row { id:"main", text { "{tick} {width}" } } }
        }
        let mut bytes = vec![];
        let mut renderer =
            Renderer::mount(VirtualDom::new(app), &mut bytes, Options::for_output(false)).unwrap();
        renderer.tick(Duration::from_millis(100)).unwrap();
        renderer.input(Input::Paste("saved".into())).unwrap();
        assert!(renderer.exited());
        assert_eq!(renderer.unmount().unwrap(), 7);
        assert_eq!(bytes, b"saved\n2 80\n");
    }

    #[test]
    fn drop_restores_terminal_after_draw_error() {
        #[derive(Default)]
        struct Sink(Vec<u8>);
        impl Write for Sink {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                if buf.windows(4).any(|s| s == b"live") {
                    return Err(io::Error::other("draw failed"));
                }
                self.0.extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut sink = Sink::default();
        assert!(Renderer::mount(VirtualDom::new(progress), &mut sink, interactive()).is_err());
        assert!(sink.0.ends_with(b"\x1b[?2004l\x1b[?25h"));
    }
}
