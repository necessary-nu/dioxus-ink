use super::Output;
use std::io::{self, Write};

#[derive(Debug, Default)]
pub(super) struct ClearState {
    frame: Option<ClearedFrame>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ClearedFrame {
    lines: Vec<String>,
    trailing_newline: bool,
    cursor: Option<(usize, usize)>,
}

impl ClearState {
    pub(super) fn remember(
        &mut self,
        live: &[String],
        trailing_newline: bool,
        cursor: Option<(usize, usize)>,
    ) {
        if !live.is_empty() || trailing_newline {
            self.frame = Some(ClearedFrame {
                lines: live.to_vec(),
                trailing_newline,
                cursor,
            });
        }
    }

    pub(super) fn matches_unmount(
        &self,
        lines: &[String],
        trailing_newline: bool,
        cursor: Option<(usize, usize)>,
    ) -> bool {
        self.frame.as_ref().is_some_and(|frame| {
            frame.lines == lines
                && frame.trailing_newline == trailing_newline
                && frame.cursor == cursor
        })
    }

    pub(super) fn matches_reader(&self, lines: &[String]) -> bool {
        self.frame
            .as_ref()
            .is_some_and(|frame| frame.lines == lines)
    }

    pub(super) fn take_lines(&mut self) -> Option<Vec<String>> {
        self.frame.take().map(|frame| frame.lines)
    }

    pub(super) fn reset(&mut self) {
        self.frame = None;
    }
}

impl<W: Write> Output<W> {
    pub(super) fn erase_live(&mut self) -> io::Result<()> {
        if !self.active || !self.options.interactive || self.options.debug {
            return Ok(());
        }
        let mut out = String::new();
        if self.options.live_reader() {
            self.erase_reader(&mut out);
        } else if !self.live.is_empty() || self.viewport.trailing_newline {
            self.erase_viewport_frame(&mut out);
        }
        if !out.is_empty() {
            self.writer.write_all(out.as_bytes())?;
        }
        self.live.clear();
        self.cursor_row = 0;
        self.viewport.trailing_newline = false;
        self.viewport.displayed_cursor = None;
        if !out.is_empty() {
            self.try_flush()?;
        }
        Ok(())
    }

    // [spec:dtui:req:ink.runtime.clear]
    pub fn clear(&mut self) -> io::Result<()> {
        if !self.active || !self.options.interactive || self.options.debug {
            return Ok(());
        }
        self.clear.remember(
            &self.live,
            self.viewport.trailing_newline,
            self.viewport.displayed_cursor,
        );
        self.erase_live()
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;
    use std::{
        cell::{Cell, RefCell},
        io::{self, Write},
        rc::Rc,
        time::Duration,
    };

    #[derive(Clone, Default)]
    struct SharedBuf(Rc<RefCell<Vec<u8>>>);

    impl SharedBuf {
        fn take_string(&self) -> String {
            String::from_utf8(self.0.take()).unwrap()
        }
    }

    impl Write for SharedBuf {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.0.borrow_mut().extend_from_slice(data);
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[derive(Clone)]
    struct PanelState {
        lines: Vec<&'static str>,
        cursor: Option<(usize, usize)>,
        version: usize,
    }

    #[derive(Clone)]
    struct SharedState {
        panel: Rc<RefCell<PanelState>>,
        stdout: Rc<Cell<Option<OutputStream>>>,
    }

    fn panel() -> Element {
        let shared = consume_context::<SharedState>();
        shared.stdout.set(Some(use_stdout()));
        let mut tick = use_signal(|| 0usize);
        use_input(true, move |_| tick += 1);
        let _ = tick();
        let state = shared.panel.borrow().clone();
        use_cursor(state.cursor);
        let version = state.version;
        rsx! {
            column {
                permanent {
                    text { key: "st0", "st0" }
                }
                for (i, line) in state.lines.iter().enumerate() {
                    text { key: "{i}", id: "l{i}-{version}", "{line}" }
                }
            }
        }
    }

    fn mount_panel(
        options: Options,
        lines: Vec<&'static str>,
        cursor: Option<(usize, usize)>,
    ) -> (Renderer<SharedBuf>, SharedBuf, SharedState) {
        let buf = SharedBuf::default();
        let shared = SharedState {
            panel: Rc::new(RefCell::new(PanelState {
                lines,
                cursor,
                version: 0,
            })),
            stdout: Rc::new(Cell::new(None)),
        };
        let dom = VirtualDom::new(panel);
        dom.provide_root_context(shared.clone());
        let config = crate::runtime::FrameOptions::from(options).with_clock(|| Duration::ZERO);
        let renderer = Renderer::mount(dom, buf.clone(), config).unwrap();
        (renderer, buf, shared)
    }

    #[derive(Clone, Copy)]
    enum Mode {
        Pipe,
        DebugPipe,
        DebugTty,
        Inline,
        Incremental,
        Fullscreen,
        Alternate,
        ScreenReader,
        NonTtyInteractive,
    }

    struct Trace {
        mode: Mode,
        rerender: bool,
        mount: String,
        clear1: String,
        clear2: String,
        after_clear: String,
        unmount: String,
    }

    fn mode_options(mode: Mode) -> Options {
        let interactive = !matches!(mode, Mode::Pipe | Mode::DebugPipe);
        let stdout_is_tty = !matches!(mode, Mode::Pipe | Mode::NonTtyInteractive);
        let rows = if matches!(mode, Mode::Fullscreen) {
            4
        } else {
            6
        };
        Options {
            columns: 20,
            rows,
            interactive,
            stdout_is_tty,
            debug: matches!(mode, Mode::DebugPipe | Mode::DebugTty),
            incremental: matches!(mode, Mode::Incremental),
            alternate_screen: matches!(mode, Mode::Alternate),
            screen_reader: matches!(mode, Mode::ScreenReader),
            ..Options::default()
        }
    }

    fn capture_mode(mode: Mode, rerender: bool) -> Trace {
        let lines = if matches!(mode, Mode::Fullscreen) {
            vec!["f0", "f1", "f2", "f3"]
        } else {
            vec!["a0", "a1"]
        };
        let cursor = matches!(mode, Mode::Inline | Mode::Incremental).then_some((1, 0));
        let (mut renderer, buf, shared) = mount_panel(mode_options(mode), lines, cursor);
        let mount = buf.take_string();
        renderer.clear().unwrap();
        let clear1 = buf.take_string();
        renderer.clear().unwrap();
        let clear2 = buf.take_string();
        if rerender {
            renderer.render().unwrap();
        } else if matches!(mode, Mode::DebugPipe) {
            shared.stdout.get().unwrap().write("msg\n");
            renderer
                .input(Input::Key(Key::press(KeyCode::Char('w'))))
                .unwrap();
        }
        let after_clear = buf.take_string();
        renderer.unmount().unwrap();
        let unmount = buf.take_string();
        Trace {
            mode,
            rerender,
            mount,
            clear1,
            clear2,
            after_clear,
            unmount,
        }
    }

    fn verify_non_interactive(trace: &Trace) -> Result<(), String> {
        if !trace.clear1.is_empty() {
            return Err(format!("non-interactive clear wrote {:?}", trace.clear1));
        }
        if matches!(trace.mode, Mode::Pipe) {
            if trace.mount != "st0\n" || trace.unmount != "a0\na1\n" {
                return Err(format!(
                    "pipe mismatch mount={:?} unmount={:?}",
                    trace.mount, trace.unmount
                ));
            }
            return Ok(());
        }
        if matches!(trace.mode, Mode::DebugPipe)
            && !trace.rerender
            && !trace.after_clear.contains("msg\nst0\na0\na1")
        {
            return Err(format!(
                "debug clear dropped live frame: {:?}",
                trace.after_clear
            ));
        }
        let expected_end = if matches!(trace.mode, Mode::DebugTty) {
            "st0\na0\na1\x1b[?25h"
        } else {
            "st0\na0\na1\n"
        };
        if !trace.unmount.ends_with(expected_end) {
            return Err(format!("debug unmount {:?}", trace.unmount));
        }
        Ok(())
    }

    fn verify_interactive(trace: &Trace) -> Result<(), String> {
        if trace.clear1.is_empty() {
            return Err("interactive clear1 was empty".into());
        }
        if matches!(trace.mode, Mode::Inline | Mode::Incremental)
            && trace.clear1 != "\x1b[?25l\x1b[1G\x1b[J"
        {
            return Err(format!("cursor clear1 {:?}", trace.clear1));
        }
        let expected_unmount = match trace.mode {
            Mode::Alternate => "\x1b[?1049l\x1b[?25h",
            Mode::NonTtyInteractive => "",
            _ => "\x1b[?25h",
        };
        if !trace.rerender {
            if !trace.after_clear.is_empty() || trace.unmount != expected_unmount {
                return Err(format!(
                    "unmount after clear redrew after={:?} unmount={:?}",
                    trace.after_clear, trace.unmount
                ));
            }
            return Ok(());
        }
        let expected_redraw = match trace.mode {
            Mode::Fullscreen => "f0\r\nf1\r\nf2\r\nf3",
            Mode::ScreenReader => "a0\na1",
            _ => "a0\r\na1\r\n",
        };
        if !trace.after_clear.contains(expected_redraw)
            || !trace.unmount.ends_with(expected_unmount)
        {
            return Err(format!(
                "rerender restore failed after={:?} unmount={:?}",
                trace.after_clear, trace.unmount
            ));
        }
        Ok(())
    }

    // [spec:dtui:req:ink.runtime.clear/test]
    #[test]
    fn clear_respects_modes_and_unmount() -> Result<(), String> {
        fn capture(mode: Mode, rerender: bool) -> Trace {
            capture_mode(mode, rerender)
        }

        fn verify(
            Trace {
                mode,
                rerender,
                mount,
                clear1,
                clear2,
                after_clear,
                unmount,
            }: Trace,
        ) -> Result<(), String> {
            if !clear2.is_empty() {
                return Err(format!("second clear emitted bytes: {clear2:?}"));
            }
            let trace = Trace {
                mode,
                rerender,
                mount,
                clear1,
                clear2,
                after_clear,
                unmount,
            };
            if matches!(mode, Mode::Pipe | Mode::DebugPipe | Mode::DebugTty) {
                verify_non_interactive(&trace)
            } else {
                verify_interactive(&trace)
            }
        }

        for mode in [
            Mode::Pipe,
            Mode::DebugPipe,
            Mode::DebugTty,
            Mode::Inline,
            Mode::Incremental,
            Mode::Fullscreen,
            Mode::Alternate,
            Mode::ScreenReader,
            Mode::NonTtyInteractive,
        ] {
            for rerender in [false, true] {
                verify(capture(mode, rerender))?;
            }
        }
        Ok(())
    }

    #[test]
    fn throttled_unmount_after_clear_respects_changes() {
        for changed in [false, true] {
            let options = Options {
                columns: 20,
                rows: 5,
                interactive: true,
                screen_reader: false,
                max_fps: 1,
                ..Options::default()
            };
            let (mut renderer, buf, shared) = mount_panel(options, vec!["steady"], None);
            buf.take_string();
            {
                let mut state = shared.panel.borrow_mut();
                state.version = 1;
                if changed {
                    state.lines = vec!["changed"];
                }
            }
            renderer
                .input(Input::Key(Key::press(KeyCode::Char('x'))))
                .unwrap();
            assert!(buf.take_string().is_empty());
            renderer.clear().unwrap();
            assert!(!buf.take_string().is_empty());
            renderer.clear().unwrap();
            assert!(buf.take_string().is_empty());
            renderer.unmount().unwrap();
            let unmount = buf.take_string();
            if changed {
                assert!(unmount.contains("changed\r\n"), "unmount={unmount:?}");
            } else {
                assert_eq!(unmount, "\x1b[?25h");
            }
        }
    }
}
