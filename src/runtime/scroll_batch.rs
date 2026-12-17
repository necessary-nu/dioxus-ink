use std::time::Duration;

use crossterm::event::{self, Event, MouseEvent, MouseEventKind};

use super::translate_mouse;
use crate::input::Input;

pub(super) fn is_scroll(kind: MouseEventKind) -> bool {
    matches!(
        kind,
        MouseEventKind::ScrollUp
            | MouseEventKind::ScrollDown
            | MouseEventKind::ScrollLeft
            | MouseEventKind::ScrollRight
    )
}

pub(super) fn drain_scroll_burst(
    first: MouseEvent,
    queued_event: &mut Option<Event>,
) -> Vec<Input> {
    let mut batch = Vec::with_capacity(8);
    batch.push(Input::Mouse(translate_mouse(first)));
    while batch.len() < 64 && event::poll(Duration::ZERO).unwrap_or(false) {
        match event::read() {
            Ok(Event::Mouse(next)) if is_scroll(next.kind) => {
                batch.push(Input::Mouse(translate_mouse(next)));
            }
            Ok(other) => {
                *queued_event = Some(other);
                break;
            }
            Err(_) => break,
        }
    }
    batch
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::input::{Input, Mouse, MouseKind, use_mouse};
    use crate::prelude::*;

    #[test]
    fn input_batch_coalesces_scroll_burst_into_single_render() {
        static RENDERS: AtomicUsize = AtomicUsize::new(0);
        static SCROLLS: AtomicUsize = AtomicUsize::new(0);

        fn app() -> Element {
            let mut offset = use_signal(|| 0isize);
            use_mouse(true, move |m| match m.kind {
                MouseKind::ScrollDown => {
                    SCROLLS.fetch_add(1, Ordering::SeqCst);
                    offset += 3;
                }
                MouseKind::ScrollUp => {
                    SCROLLS.fetch_add(1, Ordering::SeqCst);
                    offset -= 3;
                }
                _ => {}
            });
            RENDERS.fetch_add(1, Ordering::SeqCst);
            let cur = offset();
            rsx! { text { "offset={cur}" } }
        }

        RENDERS.store(0, Ordering::SeqCst);
        SCROLLS.store(0, Ordering::SeqCst);
        let options = Options {
            columns: 40,
            rows: 5,
            alternate_screen: false,
            incremental: false,
            ..Options::for_output(false)
        };
        let mut renderer = Renderer::mount(VirtualDom::new(app), io::sink(), options).unwrap();
        let before_renders = RENDERS.load(Ordering::SeqCst);

        let burst: Vec<Input> = (0..10)
            .map(|_| {
                Input::Mouse(Mouse {
                    kind: MouseKind::ScrollDown,
                    x: 5,
                    y: 2,
                    shift: false,
                    ctrl: false,
                    meta: false,
                })
            })
            .collect();
        renderer.input_batch(burst).unwrap();

        assert_eq!(SCROLLS.load(Ordering::SeqCst), 10);
        assert_eq!(RENDERS.load(Ordering::SeqCst) - before_renders, 1);
        assert!(renderer.frame.plain().contains("offset=30"));
        let _ = renderer.unmount();
    }
}
