use dioxus_ink::prelude::*;
use std::{
    cell::RefCell,
    env,
    io::{self, Write},
    rc::Rc,
    time::Duration,
};

#[derive(Clone, Default)]
struct ChunkTape {
    bytes: Rc<RefCell<Vec<u8>>>,
}

impl Write for ChunkTape {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.bytes.borrow_mut().extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl ChunkTape {
    fn take_string(&self) -> String {
        String::from_utf8(self.bytes.take()).unwrap()
    }
}

fn driven_options() -> Options {
    Options {
        columns: 40,
        rows: 4,
        interactive: false,
        stdout_is_tty: false,
        alternate_screen: true,
        screen_reader: false,
        max_fps: 1000,
        ..Options::default()
    }
    .with_kitty_keyboard(KittyKeyboardOptions::enabled())
}

fn driven_batches() -> io::Result<String> {
    fn scene() -> Element {
        let mut step = use_signal(|| 0u8);
        use_cursor(Some((2, 0)));
        use_input(true, move |_| step += 1);
        let items: &[&str] = match step() {
            0..=2 => &["b0"],
            _ => &["b0", "b1"],
        };
        let live: &[&str] = match step() {
            0 => &["live-0"],
            1 => &["live-1"],
            2 => &["live-2"],
            3 => &["live-3"],
            _ => &["final", "second"],
        };
        rsx! {
            column {
                {use_static_items(items, |item, _| rsx! { text { "{item}" } })}
                for (index, line) in live.iter().enumerate() {
                    text { key: "{index}", "{line}" }
                }
            }
        }
    }

    let tape = ChunkTape::default();
    let mut renderer = Renderer::mount_with_streams(
        VirtualDom::new(scene),
        tape.clone(),
        InputStream::from(io::empty()),
        io::sink(),
        driven_options(),
    )?;
    let mut steps = vec![tape.take_string()];
    for step in 1..=4 {
        renderer.input(Input::Key(Key::press(KeyCode::Enter)))?;
        renderer.wait_until_render_flush()?;
        if step == 4 {
            renderer.clear()?;
        }
        steps.push(tape.take_string());
    }
    renderer.unmount()?;
    steps.push(tape.take_string());
    Ok(steps.join("\x1f"))
}

fn driven_mount(scene: fn() -> Element) -> io::Result<String> {
    let tape = ChunkTape::default();
    let renderer = Renderer::mount_with_streams(
        VirtualDom::new(scene),
        tape.clone(),
        InputStream::from(io::empty()),
        io::sink(),
        driven_options(),
    )?;
    let before = tape.take_string();
    renderer.unmount()?;
    let after = tape.take_string();
    Ok([before, after].join("\x1f"))
}

fn static_only_scene() -> Element {
    use_cursor(Some((0, 0)));
    use_static_items(&["s0", "s1"], |item, _| rsx! { text { "{item}" } })
}

fn empty_scene() -> Element {
    rsx! {}
}

fn fullscreen_scene() -> Element {
    use_cursor(Some((1, 2)));
    rsx! {
        column {
            for row in 0..6 {
                text { key: "{row}", "row-{row}" }
            }
        }
    }
}

fn idle_scene() -> Element {
    use_cursor(Some((1, 0)));
    rsx! { text { "idle-only" } }
}

fn animated_scene(explicit_exit: bool) -> Element {
    let app = use_app();
    let mut active = use_signal(|| true);
    let interval = if explicit_exit { 45 } else { 60 };
    let anim = use_animation(Duration::from_millis(interval), active());
    let mut items = use_signal(|| vec![if explicit_exit { "e0" } else { "b0" }]);
    let mut step = use_signal(|| 0u8);
    let mut last_frame = use_hook(|| CopyValue::new(0u64));
    use_cursor(Some((usize::from(!explicit_exit), 0)));
    if anim.frame > *last_frame.peek() {
        last_frame.set(anim.frame);
        let current = *step.peek();
        match current {
            0 => {
                step.set(1);
                items.write().push(if explicit_exit { "e1" } else { "b1" });
            }
            1 => {
                step.set(2);
                if !explicit_exit {
                    items.write().push("b2");
                    active.set(false);
                }
            }
            _ => {}
        }
    }
    use_effect(move || {
        if explicit_exit && step() == 2 {
            app.exit_empty();
        }
    });
    let live = if explicit_exit {
        format!("frame={}", step())
    } else {
        match step() {
            0 => "working-0",
            1 => "working-1",
            _ => "done",
        }
        .to_owned()
    };
    rsx! {
        column {
            {use_static_items(&items.read(), |item, _| rsx! { text { "{item}" } })}
            text { "{live}" }
        }
    }
}

fn async_idle_scene() -> Element {
    animated_scene(false)
}

fn explicit_exit_scene() -> Element {
    animated_scene(true)
}

pub(super) fn run() -> io::Result<()> {
    match env::args().nth(2).as_deref() {
        None | Some("driven") => {
            let records = [
                driven_batches()?,
                driven_mount(static_only_scene)?,
                driven_mount(empty_scene)?,
                driven_mount(fullscreen_scene)?,
            ];
            io::stdout().write_all(records.join("\0").as_bytes())
        }
        Some("sub-idle") => dioxus_ink::runtime::run(idle_scene).map(|_| ()),
        Some("sub-empty") => dioxus_ink::runtime::run(empty_scene).map(|_| ()),
        Some("sub-async-idle") => dioxus_ink::runtime::run_with_options(
            async_idle_scene,
            Options {
                max_fps: 1000,
                ..Options::for_output(false)
            },
        )
        .map(|_| ()),
        Some("sub-explicit-exit") => dioxus_ink::runtime::run_with_options(
            explicit_exit_scene,
            Options {
                max_fps: 1000,
                ..Options::for_output(false)
            },
        )
        .map(|_| ()),
        Some(other) => Err(io::Error::other(format!("unknown pipe submode: {other}"))),
    }
}
