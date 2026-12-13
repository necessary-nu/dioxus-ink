use crate::output::Options;
use std::time::{Duration, Instant};

/// Frame hooks for a single mount. Clocks return monotonic time since mount.
pub struct FrameOptions {
    pub(super) options: Options,
    pub(super) callback: Option<Box<dyn FnMut(Duration)>>,
    clock: Option<Box<dyn Fn() -> Duration>>,
}

impl From<Options> for FrameOptions {
    fn from(options: Options) -> Self {
        Self {
            options,
            callback: None,
            clock: None,
        }
    }
}

impl Options {
    /// A captured callback replaces the function pointer for this session, including its first draw.
    pub fn with_on_render(self, callback: impl FnMut(Duration) + 'static) -> FrameOptions {
        FrameOptions {
            callback: Some(Box::new(callback)),
            ..self.into()
        }
    }

    pub(super) fn render_throttle(self) -> Duration {
        if self.debug || self.screen_reader || self.max_fps == 0 {
            Duration::ZERO
        } else {
            self.frame_period()
        }
    }

    pub(super) fn frame_period(self) -> Duration {
        let fps = if self.max_fps == 0 { 30 } else { self.max_fps };
        Duration::from_millis(1000u64.div_ceil(u64::from(fps)))
    }
}

impl FrameOptions {
    pub fn with_clock(mut self, clock: impl Fn() -> Duration + 'static) -> Self {
        self.clock = Some(Box::new(clock));
        self
    }
}

#[derive(PartialEq)]
pub(super) enum Update {
    Scheduled,
    Concurrent,
    Flush,
    Resize,
}

pub(super) struct Frames {
    period: Duration,
    origin: Instant,
    clock: Option<Box<dyn Fn() -> Duration>>,
    next: Duration,
    idle_at: Duration,
    timer: Option<Duration>,
    pub pending: bool,
}

impl Frames {
    pub fn new(config: FrameOptions) -> Self {
        Self {
            period: config.options.render_throttle(),
            origin: Instant::now(),
            clock: config.clock,
            next: Duration::ZERO,
            idle_at: Duration::ZERO,
            timer: None,
            pending: false,
        }
    }

    pub fn advance(&mut self, elapsed: Duration) {
        // Host ticks can jump ahead of the local clock during replay.
        if self.clock.is_none()
            && let Some(origin) = Instant::now().checked_sub(elapsed)
        {
            self.origin = self.origin.min(origin);
        }
    }

    pub(super) fn now(&self) -> Duration {
        if let Some(clock) = &self.clock {
            clock()
        } else {
            Duration::from_millis(self.origin.elapsed().as_millis() as u64)
        }
    }

    // [spec:dtui:req:ink.runtime.frames]
    pub fn ready(&mut self, changed: bool, request: Update) -> bool {
        // Ink reflows immediately on resize without shifting the pending frame's deadline.
        if request == Update::Resize {
            return true;
        }
        let now = self.now();
        if changed || request == Update::Flush {
            // A new burst can start after a quiet period even when its predecessor's
            // trailing draw was delayed until this same host tick.
            let throttled = matches!(request, Update::Scheduled | Update::Concurrent)
                && now < self.next
                && now < self.idle_at;
            self.idle_at = now.saturating_add(self.period);
            if throttled {
                self.pending = true;
                self.timer.get_or_insert(self.idle_at);
                return false;
            }
            self.timer = Some(self.idle_at);
        } else if self.pending && self.timer.is_some_and(|time| now >= time) {
            self.timer = None;
        } else {
            return false;
        }
        self.pending = false;
        self.next = now.saturating_add(self.period);
        true
    }

    pub fn due(&self) -> bool {
        self.pending && self.timer.is_some_and(|time| self.now() >= time)
    }

    pub fn wait(&self, timeout: Duration) -> Duration {
        if self.pending
            && let Some(time) = self.timer
        {
            timeout.min(time.saturating_sub(self.now()))
        } else {
            timeout
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use std::{
        cell::{Cell, RefCell},
        io::{self, Write},
        rc::Rc,
    };

    fn counter() -> Element {
        let mut count = use_signal(|| 0u32);
        use_input(true, move |_| count += 1);
        rsx! { text { "total {count}" } }
    }

    // [spec:dtui:req:ink.runtime.frames/test]
    #[test]
    fn paced_input_drains_on_unmount() -> Result<(), String> {
        struct Trace {
            callbacks: Vec<u64>,
            bytes: String,
            wait: Duration,
        }

        fn replay(limit: u32) -> Trace {
            let time = Rc::new(Cell::new(0));
            let timeline = Rc::new(RefCell::new(Vec::new()));
            let observer = timeline.clone();
            let callback_time = time.clone();
            let clock = time.clone();
            let config = Options {
                interactive: true,
                screen_reader: false,
                max_fps: limit,
                ..Options::default()
            }
            .with_on_render(move |_| observer.borrow_mut().push(callback_time.get()))
            .with_clock(move || Duration::from_millis(clock.get()));
            let mut output = vec![];
            let mut renderer =
                Renderer::mount(VirtualDom::new(counter), &mut output, config).unwrap();
            let key = Input::Key(Key::press(KeyCode::Enter));
            for ms in [1, 2, 49] {
                time.set(ms);
                renderer.input(key.clone()).unwrap();
            }
            let wait = renderer.frames.wait(Duration::from_secs(1));
            for ms in [50, 80, 100] {
                time.set(ms);
                renderer.tick(Duration::from_millis(ms)).unwrap();
            }
            time.set(101);
            renderer.input(key.clone()).unwrap();
            time.set(102);
            renderer.input(key).unwrap();
            renderer.unmount().unwrap();
            Trace {
                callbacks: timeline.take(),
                bytes: String::from_utf8(output).unwrap(),
                wait,
            }
        }

        fn check(
            Trace {
                callbacks,
                bytes,
                wait,
            }: Trace,
        ) -> Result<(), String> {
            if callbacks != [0, 50, 101, 102] || wait != Duration::from_millis(1) {
                return Err(format!(
                    "callbacks {callbacks:?} and remaining wait {wait:?}"
                ));
            }
            if bytes.matches("total ").count() != 4
                || !["total 0", "total 3", "total 4", "total 5"]
                    .iter()
                    .all(|s| bytes.contains(s))
            {
                return Err(format!("unexpected commits {bytes:?}"));
            }
            Ok(())
        }

        check(replay(20))
    }

    #[test]
    fn host_ticks_advance_visual_deadlines() {
        fn ticker() -> Element {
            let frame = use_animation(Duration::from_millis(10), true).frame;
            rsx! { text { "{frame}" } }
        }
        let options = Options {
            interactive: true,
            screen_reader: false,
            max_fps: 20,
            ..Options::default()
        };
        let mut renderer = Renderer::mount(VirtualDom::new(ticker), io::sink(), options).unwrap();
        for ms in [50, 100, 150] {
            renderer.tick(Duration::from_millis(ms)).unwrap();
            assert_eq!(renderer.frame.plain(), (ms / 10).to_string());
        }
    }

    #[test]
    fn a_rejected_write_has_no_render_notification() {
        struct Reject;
        impl Write for Reject {
            fn write(&mut self, data: &[u8]) -> io::Result<usize> {
                if data.windows(5).any(|s| s == b"total") {
                    return Err(io::Error::other("rejected"));
                }
                Ok(data.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let events = Rc::new(Cell::new(0));
        let callback = events.clone();
        let config = Options {
            interactive: true,
            ..Options::default()
        }
        .with_on_render(move |_| callback.set(callback.get() + 1));
        assert!(Renderer::mount(VirtualDom::new(counter), Reject, config).is_err());
        assert_eq!(events.get(), 0);
    }

    #[test]
    fn debug_and_spoken_frames_bypass_the_visual_cap() {
        for (debug, screen_reader) in [(true, false), (false, true)] {
            let count = Rc::new(Cell::new(0));
            let observed = count.clone();
            let config = Options {
                debug,
                screen_reader,
                interactive: true,
                max_fps: 1,
                ..Options::default()
            }
            .with_on_render(move |_| observed.set(observed.get() + 1))
            .with_clock(|| Duration::ZERO);
            let mut renderer =
                Renderer::mount(VirtualDom::new(counter), io::sink(), config).unwrap();
            renderer
                .input(Input::Key(Key::press(KeyCode::Enter)))
                .unwrap();
            renderer
                .input(Input::Key(Key::press(KeyCode::Enter)))
                .unwrap();
            assert_eq!(count.get(), 3);
            renderer.unmount().unwrap();
        }
    }
}
