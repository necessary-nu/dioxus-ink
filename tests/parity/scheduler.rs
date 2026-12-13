use dioxus_tui::prelude::*;
use std::{cell::Cell, io, rc::Rc, time::Duration};

#[component]
fn Meter(interval: u64) -> Element {
    let a = use_animation(Duration::from_millis(interval), true);
    let time = a.time.as_millis();
    let delta = a.delta.as_millis();
    rsx! { text { "{interval}:{a.frame}:{time}:{delta}" } }
}

fn panel() -> Element {
    let mut remaining = use_signal(|| 2);
    use_input(true, move |_| remaining -= 1);
    rsx! {
        column {
            if remaining() > 1 { Meter { interval: 20 } }
            if remaining() > 0 { Meter { interval: 30 } }
            text { "end" }
        }
    }
}

pub fn run() -> io::Result<()> {
    for (max_fps, debug) in [(20, false), (40, false), (20, true)] {
        let now = Rc::new(Cell::new(Duration::ZERO));
        let clock = now.clone();
        let redraws = Rc::new(Cell::new(0));
        let count = redraws.clone();
        let config = Options {
            columns: 20,
            max_fps,
            debug,
            ..Default::default()
        }
        .with_on_render(move |_| count.set(count.get() + 1))
        .with_clock(move || clock.get());
        let mut r = Renderer::mount(VirtualDom::new(panel), io::sink(), config)?;
        for step in include_str!("scheduler.txt").split_whitespace() {
            if step.starts_with("remove-") {
                r.input(Input::Key(Key::press(KeyCode::Enter)))?;
            } else {
                now.set(Duration::from_millis(step.parse().unwrap()));
                r.tick(now.get())?;
            }
            let due = if debug {
                r.next_animation_tick()
                    .map(|t| t.as_millis().to_string())
                    .unwrap_or_default()
            } else {
                String::new()
            };
            println!(
                "{max_fps} {step} {} {due} {}",
                redraws.get(),
                r.frame.plain().replace('\n', " ")
            );
        }
        r.unmount()?;
    }
    Ok(())
}
