use super::use_app;
use dioxus_core::prelude::*;
use std::time::Duration;

const MIN: Duration = Duration::from_millis(1);
const MAX: Duration = Duration::from_millis(i32::MAX as u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimationInterval(Duration);

impl From<Duration> for AnimationInterval {
    fn from(value: Duration) -> Self {
        Self(value.clamp(MIN, MAX))
    }
}

impl From<Option<f64>> for AnimationInterval {
    fn from(milliseconds: Option<f64>) -> Self {
        let ms = milliseconds.filter(|n| n.is_finite()).unwrap_or(100.);
        Self(Duration::from_secs_f64(
            ms.clamp(1., i32::MAX as f64) / 1000.,
        ))
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Animation {
    pub frame: u64,
    pub time: Duration,
    pub delta: Duration,
    generation: Option<Signal<u64>>,
}

impl Animation {
    /// Restart even if called from a callback that captured an earlier snapshot.
    pub fn reset(self) {
        if let Some(mut generation) = self.generation
            && let Ok(mut key) = generation.try_write()
        {
            *key = key.wrapping_add(1);
        }
    }
}

#[derive(Default)]
struct Clock {
    interval: Option<Duration>,
    start: Duration,
    generation: u64,
    sample: Animation,
}

impl Clock {
    // [spec:dtui:req:ink.hooks.clock]
    fn sample(&mut self, now: Duration, interval: Option<Duration>, generation: u64) -> Animation {
        if generation != self.generation || (interval.is_some() && self.interval != interval) {
            self.start = now;
            self.sample = Animation::default();
            self.generation = generation;
        }
        self.interval = interval;
        if let Some(interval) = interval {
            let time = now.saturating_sub(self.start);
            let frames = time.as_nanos() / interval.as_nanos();
            let frame = u64::try_from(frames).unwrap_or(u64::MAX);
            if self.sample.frame != frame {
                self.sample.frame = frame;
                self.sample.delta = time.saturating_sub(self.sample.time);
                self.sample.time = time;
            }
        }
        self.sample
    }
}

/// Pass a Duration or optional milliseconds. None uses 100 ms and defaults to active.
/// Pausing retains the last sample. Reactivation and interval changes restart at zero.
pub fn use_animation(
    interval: impl Into<AnimationInterval>,
    active: impl Into<Option<bool>>,
) -> Animation {
    let app = use_app();
    if app.headless {
        return Animation::default();
    }
    let mut scheduler = app.animations;
    let tick = use_signal(|| Duration::ZERO);
    use_drop(move || {
        if let Ok(mut slots) = scheduler.try_write() {
            slots.unsubscribe(tick);
        }
    });
    let mut clock = use_hook(|| CopyValue::new(Clock::default()));
    let generation = use_signal(|| 0u64);
    let active = active.into().unwrap_or(true);
    let interval = active.then(|| interval.into().0);
    let key = generation();
    let mut clock = clock.write();
    let mut now = if active { tick() } else { *tick.peek() };
    if interval != clock.interval || key != clock.generation {
        now = scheduler.write().restart(tick, interval);
    }
    let mut sample = clock.sample(now, interval, key);
    sample.generation = Some(generation);
    sample
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    // [spec:dtui:req:ink.hooks.clock/test]
    #[test]
    fn clock_restarts_only_on_normalized_changes() -> Result<(), String> {
        struct Trace {
            actual: Vec<(u64, u128, u128)>,
        }

        fn drive(origin: Duration) -> Trace {
            let mut clock = Clock::default();
            let samples = [
                (0, Some(0.), 0),
                (3, Some(-5.), 0),
                (4, None, 0),
                (20, None, 0),
                (21, Some(50.), 0),
                (71, Some(50.), 0),
                (96, Some(25.), 0),
                (150, Some(25.), 0),
                (150, Some(25.), 1),
                (175, Some(25.), 1),
                (240, None, 2),
            ];
            let mut actual = Vec::new();
            for (ms, interval, generation) in samples {
                let active = interval.map(|n| AnimationInterval::from(Some(n)).0);
                let sample = clock.sample(origin + Duration::from_millis(ms), active, generation);
                actual.push((
                    sample.frame,
                    sample.time.as_millis(),
                    sample.delta.as_millis(),
                ));
            }
            Trace { actual }
        }

        fn assert_samples(Trace { actual }: Trace) -> Result<(), String> {
            let expected = [
                (0, 0, 0),
                (3, 3, 3),
                (3, 3, 3),
                (3, 3, 3),
                (0, 0, 0),
                (1, 50, 50),
                (0, 0, 0),
                (2, 54, 54),
                (0, 0, 0),
                (1, 25, 25),
                (0, 0, 0),
            ];
            if actual != expected {
                return Err(format!("animation samples {actual:?}"));
            }
            Ok(())
        }

        for origin in [Duration::ZERO, Duration::from_secs(3)] {
            assert_samples(drive(origin))?;
        }
        Ok(())
    }

    #[test]
    fn intervals_match_timer_bounds() {
        for value in [
            None,
            Some(f64::NAN),
            Some(f64::INFINITY),
            Some(f64::NEG_INFINITY),
        ] {
            assert_eq!(AnimationInterval::from(value).0, Duration::from_millis(100));
        }
        assert_eq!(AnimationInterval::from(Duration::MAX).0, MAX);
        assert_eq!(AnimationInterval::from(Duration::ZERO).0, MIN);
        assert_eq!(
            AnimationInterval::from(Some(2.5)).0,
            Duration::from_micros(2500)
        );
    }

    #[test]
    fn resetting_one_animation_keeps_other_clocks_running() {
        fn pair() -> Element {
            let a = use_animation(None, None);
            let b = use_animation(Duration::from_millis(50), true);
            use_paste(true, move |_| a.reset());
            rsx! { text { "{a.frame}/{b.frame}" } }
        }

        let mut renderer =
            Renderer::mount(VirtualDom::new(pair), std::io::sink(), Options::default()).unwrap();
        renderer.tick(Duration::from_millis(135)).unwrap();
        assert_eq!(renderer.frame.plain(), "1/2");
        renderer.input(Input::Paste(String::new())).unwrap();
        assert_eq!(renderer.frame.plain(), "0/2");
        renderer.tick(Duration::from_millis(234)).unwrap();
        assert_eq!(renderer.frame.plain(), "0/4");
        renderer.tick(Duration::from_millis(235)).unwrap();
        assert_eq!(renderer.frame.plain(), "1/4");
    }
}
