use dioxus_core::prelude::*;
use std::time::Duration;

struct Subscriber {
    tick: Signal<Duration>,
    interval: Duration,
    start: Duration,
    due: Duration,
    allowed: Duration,
}

pub(super) struct Scheduler {
    pub(super) now: Duration,
    throttle: Duration,
    subscribers: Vec<Subscriber>,
}

impl Scheduler {
    pub fn new(throttle: Duration) -> Self {
        Self {
            now: Duration::ZERO,
            throttle,
            subscribers: Vec::new(),
        }
    }

    pub fn unsubscribe(&mut self, tick: Signal<Duration>) {
        self.subscribers.retain(|entry| entry.tick != tick);
    }

    pub fn restart(&mut self, tick: Signal<Duration>, interval: Option<Duration>) -> Duration {
        self.unsubscribe(tick);
        if let Some(interval) = interval {
            self.subscribers.push(Subscriber {
                tick,
                interval,
                start: self.now,
                due: self.now.saturating_add(interval),
                allowed: self.now.saturating_add(self.throttle),
            });
        }
        self.now
    }

    pub fn next(&self) -> Option<Duration> {
        self.subscribers.iter().map(|entry| entry.due).min()
    }

    // [spec:dtui:req:ink.hooks.scheduler]
    pub fn advance(&mut self, now: Duration) {
        self.now = now;
        for entry in &mut self.subscribers {
            if now < entry.due {
                continue;
            }
            // Deadlines stay on the original interval grid, even when a late or throttled tick skips frames.
            let phase = (now - entry.start).as_nanos() % entry.interval.as_nanos();
            entry.due = now.saturating_add(entry.interval - Duration::from_nanos(phase as u64));
            if now >= entry.allowed {
                entry.allowed = now.saturating_add(self.throttle);
                entry.tick.set(now);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;
    use std::{cell::Cell, io, rc::Rc, time::Duration};

    fn pair() -> Element {
        let mut active = use_signal(|| true);
        use_input(true, move |_| active.toggle());
        let fast = use_animation(Duration::from_millis(20), active());
        let slow = use_animation(Duration::from_millis(30), active());
        let a = fast.delta.as_millis();
        let b = slow.delta.as_millis();
        rsx! { text { "{fast.frame}/{a} {slow.frame}/{b}" } }
    }

    // [spec:dtui:req:ink.hooks.scheduler/test]
    #[test]
    fn subscribers_share_deadlines_and_skip_missed_frames() -> Result<(), String> {
        struct Trace {
            max_fps: u32,
            deadlines: Vec<Option<u128>>,
            redraws: Vec<u32>,
            delayed: String,
            paused: String,
            resumed: String,
        }

        fn replay(max_fps: u32) -> Trace {
            let time = Rc::new(Cell::new(Duration::ZERO));
            let clock = time.clone();
            let draws = Rc::new(Cell::new(0));
            let count = draws.clone();
            let config = Options {
                interactive: true,
                screen_reader: false,
                max_fps,
                ..Options::default()
            }
            .with_on_render(move |_| count.set(count.get() + 1))
            .with_clock(move || clock.get());
            let mut view = Renderer::mount(VirtualDom::new(pair), io::sink(), config).unwrap();
            let mut deadlines = Vec::new();
            let mut redraws = Vec::new();
            for ms in [19, 20, 30, 40, 60, 267, 270, 280, 300, 320] {
                time.set(Duration::from_millis(ms));
                view.tick(time.get()).unwrap();
                deadlines.push(view.next_animation_tick().map(|t| t.as_millis()));
                redraws.push(draws.get());
            }
            let delayed = view.frame.plain();
            let toggle = Input::Key(Key::press(KeyCode::Enter));
            view.input(toggle.clone()).unwrap();
            time.set(Duration::from_millis(500));
            view.tick(time.get()).unwrap();
            deadlines.push(view.next_animation_tick().map(|t| t.as_millis()));
            let paused = view.frame.plain();
            view.input(toggle).unwrap();
            deadlines.push(view.next_animation_tick().map(|t| t.as_millis()));
            time.set(Duration::from_millis(560));
            view.tick(time.get()).unwrap();
            let resumed = view.frame.plain();
            view.unmount().unwrap();
            Trace {
                max_fps,
                deadlines,
                redraws,
                delayed,
                paused,
                resumed,
            }
        }

        fn check(
            Trace {
                max_fps,
                deadlines,
                redraws,
                delayed,
                paused,
                resumed,
            }: Trace,
        ) -> Result<(), String> {
            let mut expected = [20, 30, 40, 60, 80, 270, 280, 300, 320, 330]
                .map(Some)
                .to_vec();
            expected.extend([None, Some(520)]);
            let (counts, cells) = match max_fps {
                20 => ([1, 1, 1, 1, 2, 3, 3, 3, 3, 4], "16/53 8/207"),
                40 => ([1, 1, 2, 2, 3, 5, 5, 5, 6, 6], "15/33 10/33"),
                1000 => ([1, 2, 3, 4, 5, 6, 7, 8, 9, 10], "16/20 10/30"),
                _ => return Err(format!("missing expectations for {max_fps} FPS")),
            };
            if deadlines != expected || redraws != counts {
                return Err(format!(
                    "{max_fps} FPS host wakeups {deadlines:?}, redraws {redraws:?}"
                ));
            }
            if delayed != cells || paused != delayed || resumed != "3/60 2/60" {
                return Err(format!(
                    "delayed {delayed}, paused {paused}, resumed {resumed}"
                ));
            }
            Ok(())
        }
        for max_fps in [20, 40, 1000] {
            check(replay(max_fps))?;
        }
        Ok(())
    }
}
