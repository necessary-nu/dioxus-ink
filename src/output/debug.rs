use super::{NodeId, Output, TerminalTree};
use crate::runtime::Channel;
use std::{
    io::{self, Write},
    time::Duration,
};

impl<W: Write> Output<W> {
    pub(super) fn debug_write(
        &mut self,
        channel: Channel,
        data: &[u8],
        stderr: &mut dyn Write,
    ) -> io::Result<()> {
        let mut bytes = Vec::new();
        let result = match channel {
            Channel::Stdout => bytes.write_all(data),
            Channel::Stderr => stderr.write_all(data).and_then(|_| stderr.flush()),
        };
        bytes.extend_from_slice(self.history.as_bytes());
        bytes.extend_from_slice(self.live.join("\n").as_bytes());
        self.writer.write_all(&bytes)?;
        self.writer.flush()?;
        result
    }

    // [spec:dtui:req:ink.host.debug]
    pub(super) fn debug_frame(
        &mut self,
        tree: &TerminalTree,
        lines: &[String],
        pending: &[(NodeId, &[NodeId])],
        permanent: &str,
        duration: Duration,
    ) -> io::Result<()> {
        if self.debug_group.is_some_and(|id| tree.get(id).is_none()) {
            self.history.clear();
            self.debug_group = None;
        }
        let mut snapshot = self.history.clone();
        snapshot.push_str(permanent);
        snapshot.push_str(&lines.join("\n"));
        self.writer.write_all(snapshot.as_bytes())?;
        self.report_frame(duration)?;
        if let Some(&(id, _)) = pending.first() {
            // Static commits its consumed index in a second render, including when a list shrinks.
            self.writer.write_all(snapshot.as_bytes())?;
            self.report_frame(duration)?;
            self.debug_group = Some(id);
            self.history.push_str(permanent);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;
    use std::{cell::Cell, rc::Rc, time::Duration};

    fn panel() -> Element {
        let mut step = use_signal(|| 0usize);
        use_input(true, move |_| step += 1);
        let count = if step() < 2 { 1 } else { 2 };
        rsx! {
            column {
                permanent {
                    for i in 0..count {
                        text { key: "{i}", "{i}" }
                    }
                }
                text { "x" }
            }
        }
    }

    // [spec:dtui:req:ink.host.debug/test]
    #[test]
    fn debug_snapshots_preserve_history_and_skip_idle_ticks() -> Result<(), String> {
        struct Trace {
            interactive: bool,
            bytes: String,
            callbacks: Vec<usize>,
        }
        fn capture(interactive: bool) -> Trace {
            let count = Rc::new(Cell::new(0));
            let callback = count.clone();
            let config = Options {
                interactive,
                debug: true,
                screen_reader: false,
                max_fps: 1,
                ..Options::default()
            }
            .with_on_render(move |_| callback.set(callback.get() + 1))
            .with_clock(|| Duration::ZERO);
            let mut out = vec![];
            let mut renderer = Renderer::mount(VirtualDom::new(panel), &mut out, config).unwrap();
            let mut callbacks = vec![count.get()];
            renderer.tick(Duration::ZERO).unwrap();
            callbacks.push(count.get());
            renderer.render().unwrap();
            callbacks.push(count.get());
            for _ in 0..2 {
                renderer
                    .input(Input::Key(Key::press(KeyCode::Enter)))
                    .unwrap();
                callbacks.push(count.get());
            }
            renderer.unmount().unwrap();
            callbacks.push(count.get());
            Trace {
                interactive,
                bytes: String::from_utf8(out).unwrap(),
                callbacks,
            }
        }
        fn check(
            Trace {
                interactive,
                bytes,
                callbacks,
            }: Trace,
        ) -> Result<(), String> {
            let ending = if interactive { "\x1b[?25h" } else { "\n" };
            let expected = "0\nx".repeat(4) + &"0\n1\nx".repeat(3) + ending;
            if bytes != expected || callbacks != [2, 2, 3, 4, 6, 7] {
                return Err(format!(
                    "interactive={interactive} wrote {bytes:?} at {callbacks:?}"
                ));
            }
            Ok(())
        }
        check(capture(false))?;
        check(capture(true))
    }
}
