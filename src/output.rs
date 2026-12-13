use crate::{
    Frame,
    ansi::{Depth, move_to},
    input::KittyFlags,
    layout::Target,
    tree::{Kind, NodeId, TerminalTree},
};
use std::{
    collections::HashMap,
    io::{self, Write},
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
    /// A flag selection alone does not enable the keyboard protocol.
    pub kitty_flags: KittyFlags,
    pub exit_on_ctrl_c: bool,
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
            kitty_flags: KittyFlags::default(),
            exit_on_ctrl_c: true,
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

mod debug;
mod permanent;
mod reader_live;
mod sync;
mod writers;
pub use permanent::use_static_items;

impl TerminalTree {
    pub(crate) fn describe(&self, id: NodeId, parent_role: Option<&str>) -> String {
        let node = &self[id];
        if node.flag("aria_hidden", false)
            || node.string("display") == Some("none")
            || node.tag() == Some("permanent")
        {
            return String::new();
        }
        if let Kind::Text(s) = &node.kind {
            return clean(s);
        }
        if node.tag() == Some("newline") {
            return "\n".repeat(node.number("count").unwrap_or(1.) as usize);
        }
        let role = node.string("aria_role");
        let mut label = if let Some(s) = node.reader_label() {
            clean(s)
        } else {
            let mut children: Vec<_> = node
                .children
                .iter()
                .map(|&id| self.describe(id, role))
                .filter(|s| !s.is_empty())
                .collect();
            if node.direction().ends_with("-reverse") {
                children.reverse();
            }
            let sep = if matches!(node.tag(), Some("text" | "transform")) {
                ""
            } else if node.direction().starts_with("row") {
                " "
            } else {
                "\n"
            };
            children.join(sep)
        };
        if let Some(state) = node.string("aria_state").filter(|s| !s.is_empty()) {
            label = format!("({}) {label}", clean(state));
        }
        if let Some(role) = role.filter(|&r| Some(r) != parent_role) {
            label = format!("{}: {label}", clean(role));
        }
        label
    }

    fn spoken(&self, ids: &[NodeId]) -> Vec<String> {
        ids.iter()
            .map(|&id| self.describe(id, None))
            .filter(|s| !s.is_empty())
            .flat_map(|s| s.split('\n').map(str::to_owned).collect::<Vec<_>>())
            .collect()
    }
}

fn clean(s: &str) -> String {
    s.chars()
        .filter(|&c| !c.is_control() || c == '\n' || c == '\t')
        .collect()
}

pub struct Output<W: Write> {
    writer: W,
    pub(crate) on_render: Option<Box<dyn FnMut(std::time::Duration)>>,
    pub(crate) options: Options,
    lengths: HashMap<NodeId, usize>,
    live: Vec<String>,
    cursor_row: usize,
    pub(crate) cursor: Option<(usize, usize)>,
    active: bool,
    history: String,
    debug_group: Option<NodeId>,
    paste: bool,
    pub(crate) flush_pending: bool,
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
    pub fn new(writer: W, mut options: Options) -> io::Result<Self> {
        options.alternate_screen &= options.interactive && options.stdout_is_tty;
        let mut output = Self {
            writer,
            on_render: None,
            options,
            lengths: HashMap::new(),
            live: vec![],
            cursor_row: 0,
            cursor: None,
            active: false,
            history: String::new(),
            debug_group: None,
            paste: false,
            flush_pending: false,
        };
        output.resume()?;
        Ok(output)
    }

    pub fn resume(&mut self) -> io::Result<()> {
        if self.active {
            return Ok(());
        }
        self.active = true;
        if self.options.interactive {
            if self.options.alternate_screen {
                self.writer.write_all(b"\x1b[?1049h")?;
            }
            if self.options.stdout_is_tty
                && (self.options.alternate_screen
                    || (!self.options.live_reader() && !self.options.debug))
            {
                self.writer.write_all(b"\x1b[?25l")?;
            }
            if self.options.kitty_keyboard {
                write!(
                    self.writer,
                    "\x1b[>{}u",
                    self.options.kitty_flags.wire_bits()
                )?;
            }
            if self.options.alternate_screen {
                self.writer.write_all(self.history.as_bytes())?;
            }
        }
        self.try_flush()
    }

    pub(crate) fn set_paste(&mut self, enabled: bool) -> io::Result<()> {
        if self.options.interactive && self.paste != enabled {
            self.writer.write_all(if enabled {
                b"\x1b[?2004h"
            } else {
                b"\x1b[?2004l"
            })?;
            self.paste = enabled;
        }
        Ok(())
    }

    pub fn resize(&mut self, columns: usize, rows: usize) -> io::Result<()> {
        if (columns, rows) != (self.options.columns, self.options.rows) {
            if self.options.live_reader() {
                if columns < self.options.columns {
                    self.clear()?;
                }
            } else {
                self.cursor_row = self.cursor_row.min(rows.saturating_sub(1));
                self.live.truncate(rows);
                self.clear()?;
            }
            self.options.columns = columns;
            self.options.rows = rows;
        }
        Ok(())
    }

    fn erase(&mut self, out: &mut String) {
        if self.options.live_reader() {
            self.erase_reader(out);
        } else if self.options.interactive && !self.options.debug && !self.live.is_empty() {
            if self.options.stdout_is_tty && self.cursor.is_some() {
                out.push_str("\x1b[?25l");
            }
            move_to(out, self.cursor_row, 0, 0);
            for i in 0..self.live.len() {
                if i > 0 {
                    out.push_str("\x1b[1B");
                }
                out.push_str("\x1b[2K");
            }
            move_to(out, self.live.len() - 1, 0, 0);
        }
        self.live.clear();
        self.cursor_row = 0;
    }

    pub fn clear(&mut self) -> io::Result<()> {
        let mut out = String::new();
        self.erase(&mut out);
        self.writer.write_all(out.as_bytes())?;
        self.try_flush()
    }

    pub fn log(&mut self, message: &str) -> io::Result<()> {
        self.clear()?;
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
        let render_lines = |frame: &Frame| {
            if opts.debug {
                frame.string_rows()
            } else {
                frame.lines(opts.interactive)
            }
        };
        let depth = Depth::detect(Depth::TrueColor);
        let frame = tree.layout_at_depth(
            opts.columns,
            if opts.interactive && !opts.debug {
                opts.rows
            } else {
                usize::MAX
            },
            depth,
            opts.screen_reader,
        )?;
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
                tree.spoken(ids)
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
            self.present(live, cursor, &permanent)?;
            self.report_frame(duration)?;
        }
        tree.commit_items(&mut self.lengths, &pending);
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
        if self.options.live_reader() {
            self.synchronized(|output| output.present_reader(lines, permanent))?;
            self.cursor = cursor;
            return Ok(());
        }
        let mut out = String::new();
        let same = self.live == lines && self.cursor == cursor;
        if !permanent.is_empty() {
            self.erase(&mut out);
            out.push_str(permanent);
            if self.options.alternate_screen {
                self.history.push_str(permanent);
            }
        }
        if self.options.interactive && (!permanent.is_empty() || !same) {
            self.redraw(&mut out, &lines, cursor);
        }
        if !out.is_empty() {
            self.synchronized(|output| output.writer.write_all(out.as_bytes()))?;
        }
        self.live = lines;
        self.cursor = cursor;
        Ok(())
    }

    // [spec:dtui:req:ink.host.incremental]
    fn update_rows(&mut self, out: &mut String, lines: &[String]) {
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
                let (column, style, suffix) = if old_len == lines.len() {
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

    fn redraw(&mut self, out: &mut String, lines: &[String], cursor: Option<(usize, usize)>) {
        if self.options.stdout_is_tty {
            out.push_str("\x1b[?25l");
        }
        if self.options.incremental && !self.live.is_empty() {
            self.update_rows(out, lines);
        } else {
            self.erase(out);
            out.push_str(&lines.join("\r\n"));
            self.cursor_row = lines.len().saturating_sub(1);
        }
        if let Some((x, y)) = cursor.filter(|&(x, y)| {
            self.options.stdout_is_tty && x < self.options.columns && y < lines.len()
        }) {
            move_to(out, self.cursor_row, y, x);
            self.cursor_row = y;
            out.push_str("\x1b[?25h");
        } else if !lines.is_empty()
            && lines.len() < self.options.rows
            && !self.options.screen_reader
        {
            move_to(out, self.cursor_row, lines.len() - 1, 0);
            out.push_str("\r\n");
            self.cursor_row = lines.len();
        }
    }

    pub fn suspend(&mut self) -> io::Result<()> {
        let result = self.clear();
        result.and(self.finish())
    }

    pub fn finish(&mut self) -> io::Result<()> {
        if !self.active {
            return Ok(());
        }
        self.active = false;
        let mut out = String::new();
        if self.options.debug && !self.options.interactive {
            out.push('\n');
        }
        if self.options.interactive {
            if self.cursor_row < self.live.len()
                && !self.options.debug
                && !self.options.live_reader()
            {
                move_to(&mut out, self.cursor_row, self.live.len() - 1, 0);
                out.push_str("\r\n");
            }
            if self.options.kitty_keyboard {
                out.push_str("\x1b[<u");
            }
            if self.paste {
                out.push_str("\x1b[?2004l");
                self.paste = false;
            }
            if self.options.alternate_screen {
                out.push_str("\x1b[?1049l");
            }
            if self.options.stdout_is_tty {
                out.push_str("\x1b[?25h");
            }
        } else if !self.options.debug && !self.live.is_empty() {
            out.push_str(&self.live.join("\n"));
            out.push('\n');
        }
        self.live.clear();
        self.writer.write_all(out.as_bytes())?;
        self.flush_pending = false;
        self.writer.flush()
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
        let mut renderer =
            Renderer::mount(VirtualDom::new(progress), &mut bytes, Options::default()).unwrap();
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
        opts.kitty_keyboard = true;
        opts.kitty_flags = KittyFlags::DISAMBIGUATE_ESCAPE_CODES
            | KittyFlags::REPORT_EVENT_TYPES
            | KittyFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES;
        let mut renderer = Renderer::mount(VirtualDom::new(progress), &mut bytes, opts).unwrap();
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
        assert_eq!(
            output
                .matches("\x1b[1;38;2;120;154;188mfixed\x1b[0m")
                .count(),
            1
        );
        assert!(output.contains("\x1b[6C\x1b[K1"));
        assert!(output.contains("\x1b[2C\x1b[?25h"));
        assert!(output.contains("\x1b[1B\r\n"));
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
            Renderer::mount(VirtualDom::new(app), &mut bytes, Options::default()).unwrap();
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
