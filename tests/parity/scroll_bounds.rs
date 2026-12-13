use dioxus_ink::prelude::*;
use std::{
    cell::{Cell, RefCell},
    io::{self, Write},
    rc::Rc,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ContentMode {
    Full,
    Mid,
    Small,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Bounds {
    columns: usize,
    rows: usize,
    offset_x: i32,
    offset_y: i32,
    max_x: usize,
    max_y: usize,
    client_width: usize,
    client_height: usize,
    content_width: usize,
    content_height: usize,
}

#[derive(Default, Clone)]
struct Probe {
    bounds: Rc<Cell<Bounds>>,
    last_frame: Rc<RefCell<String>>,
}

impl Write for Probe {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let text = String::from_utf8_lossy(data);
        if !text.is_empty() && text != "\n" {
            *self.last_frame.borrow_mut() = text.into_owned();
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn scroll_panel(probe: Probe) -> Element {
    let (columns, rows) = use_window_size();
    let mut req_x = use_signal(|| 0i32);
    let mut req_y = use_signal(|| 0i32);
    let mut bordered = use_signal(|| true);
    let mut mode = use_signal(|| ContentMode::Full);

    let viewport_ref = use_box_ref();
    let content_ref = use_box_ref();
    let viewport = use_box_metrics(viewport_ref).unwrap_or_default();
    let content = use_box_metrics(content_ref).unwrap_or_default();

    let max_x = content.width.saturating_sub(viewport.client_width);
    let max_y = content.height.saturating_sub(viewport.client_height);
    let offset_x = req_x().clamp(0, max_x as i32);
    let offset_y = req_y().clamp(0, max_y as i32);

    use_input(true, move |key| match key.code {
        KeyCode::Char('r') => req_x += 1,
        KeyCode::Char('l') => req_x -= 1,
        KeyCode::Char('d') => req_y += 1,
        KeyCode::Char('u') => req_y -= 1,
        KeyCode::Char('M') => {
            req_x.set(10);
            req_y.set(10);
        }
        KeyCode::Char('N') => {
            req_x.set(-3);
            req_y.set(-2);
        }
        KeyCode::Char('0') => {
            req_x.set(0);
            req_y.set(0);
        }
        KeyCode::Char('1') => {
            req_x.set(1);
            req_y.set(0);
        }
        KeyCode::Char('2') => {
            req_x.set(0);
            req_y.set(1);
        }
        KeyCode::Char('3') => {
            req_x.set(1);
            req_y.set(1);
        }
        KeyCode::Char('4') => {
            req_x.set(4);
            req_y.set(4);
        }
        KeyCode::Char('b') => bordered.set(!bordered()),
        KeyCode::Char('f') => mode.set(ContentMode::Full),
        KeyCode::Char('m') => mode.set(ContentMode::Mid),
        KeyCode::Char('s') => mode.set(ContentMode::Small),
        _ => {}
    });

    probe.bounds.set(Bounds {
        columns,
        rows,
        offset_x,
        offset_y,
        max_x,
        max_y,
        client_width: viewport.client_width,
        client_height: viewport.client_height,
        content_width: content.width,
        content_height: content.height,
    });

    let vp_height = rows.saturating_sub(3).max(3);
    let (content_width, pad_x, pad_bottom) = match mode() {
        ContentMode::Full => (9usize, 0usize, 0usize),
        ContentMode::Mid => (8usize, 1usize, 1usize),
        ContentMode::Small => (3usize, 0usize, 0usize),
    };

    rsx! {
        column {
            text { "TOP" }
            row {
                column { flex_shrink: 0,
                    for i in 0..vp_height {
                        text { key: "l-{i}", "L{i}" }
                    }
                }
                row {
                    box_ref: viewport_ref,
                    flex_grow: 1,
                    height: vp_height,
                    border_style: bordered().then_some("single"),
                    overflow: "hidden",
                    align_items: "flex-start",
                    content_offset_x: offset_x,
                    content_offset_y: offset_y,
                    column {
                        box_ref: content_ref,
                        flex_shrink: 0,
                        width: content_width,
                        padding_x: pad_x,
                        padding_bottom: pad_bottom,
                        match mode() {
                            ContentMode::Full => rsx! {
                                text { "A界B漢C" }
                                text { color: "cyan", background_color: "blue", "😀e\u{301}文字Z" }
                                text { background_color: "red", "01界23文4" }
                                text { "中a漢b界c" }
                                text { "end界!" }
                            },
                            ContentMode::Mid => rsx! {
                                text { color: "cyan", background_color: "blue", "x界y文" }
                                text { background_color: "red", "a😀b漢" }
                                text { "hi界" }
                            },
                            ContentMode::Small => rsx! {
                                text { color: "cyan", background_color: "blue", "界!" }
                            },
                        }
                    }
                }
                column { flex_shrink: 0,
                    for i in 0..vp_height {
                        text { key: "r-{i}", "R{i}" }
                    }
                }
            }
            text { "BOT" }
        }
    }
}

enum Action {
    Keys(&'static str),
    Resize(usize, usize),
}

#[derive(Debug)]
struct Step {
    bounds: Bounds,
    frame: String,
    #[cfg(test)]
    plain: String,
}

fn replay(interactive: bool, debug: bool) -> io::Result<Vec<Step>> {
    let probe = Probe::default();
    let dom = VirtualDom::new_with_props(scroll_panel, probe.clone());
    let mut view = Renderer::mount(
        dom,
        probe.clone(),
        Options {
            columns: 11,
            rows: 7,
            interactive,
            debug,
            max_fps: 0,
            ..Default::default()
        },
    )?;

    let mut steps = Vec::new();
    let mut record = |view: &mut Renderer<Probe>| -> io::Result<()> {
        view.wait_until_render_flush()?;
        steps.push(Step {
            bounds: probe.bounds.get(),
            frame: probe.last_frame.borrow().clone(),
            #[cfg(test)]
            plain: view.frame.plain(),
        });
        Ok(())
    };

    record(&mut view)?;
    let script = [
        Action::Keys("r"),
        Action::Keys("rd"),
        Action::Keys("rd"),
        Action::Keys("M"),
        Action::Keys("N"),
        Action::Keys("Mb"),
        Action::Keys("3"),
        Action::Keys("0"),
        Action::Keys("bM"),
        Action::Keys("m"),
        Action::Keys("s"),
        Action::Keys("f"),
        Action::Resize(14, 9),
        Action::Resize(17, 11),
        Action::Resize(10, 6),
        Action::Keys("4"),
        Action::Resize(7, 6),
        Action::Keys("1"),
        Action::Keys("2"),
    ];

    for action in script {
        match action {
            Action::Keys(keys) => {
                for ch in keys.chars() {
                    view.input(Input::Key(Key::press(KeyCode::Char(ch))))?;
                }
            }
            Action::Resize(cols, rows) => {
                view.resize(cols, rows)?;
            }
        }
        record(&mut view)?;
    }

    view.unmount()?;
    Ok(steps)
}

pub(super) fn run() -> io::Result<()> {
    let mut out = io::stdout().lock();
    for (i, step) in replay(false, true)?.into_iter().enumerate() {
        if i > 0 {
            out.write_all(b"\0")?;
        }
        let b = step.bounds;
        write!(
            out,
            "{} {} {} {} {} {} {} {} {} {}\n{}",
            b.columns,
            b.rows,
            b.offset_x,
            b.offset_y,
            b.max_x,
            b.max_y,
            b.client_width,
            b.client_height,
            b.content_width,
            b.content_height,
            step.frame
        )?;
    }
    out.flush()
}

// [spec:dtui:req:ink.layout.scroll/test]
#[test]
fn scroll_bounds_clamp_through_unicode_shrink_and_resize() -> Result<(), String> {
    struct Summary {
        interactive: bool,
        debug: bool,
        steps: io::Result<Vec<Step>>,
    }

    fn execute(interactive: bool, debug: bool) -> Summary {
        Summary {
            interactive,
            debug,
            steps: replay(interactive, debug),
        }
    }

    fn verify(
        Summary {
            interactive,
            debug,
            steps,
        }: Summary,
    ) -> Result<(), String> {
        let mode = format!("interactive={interactive}, debug={debug}");
        let steps = steps.map_err(|error| format!("{mode}: {error}"))?;
        let expected_bounds = [
            (11, 7, 0, 0, 4, 3, 5, 2, 9, 5),
            (11, 7, 1, 0, 4, 3, 5, 2, 9, 5),
            (11, 7, 2, 1, 4, 3, 5, 2, 9, 5),
            (11, 7, 3, 2, 4, 3, 5, 2, 9, 5),
            (11, 7, 4, 3, 4, 3, 5, 2, 9, 5),
            (11, 7, 0, 0, 4, 3, 5, 2, 9, 5),
            (11, 7, 2, 1, 2, 1, 7, 4, 9, 5),
            (11, 7, 1, 1, 2, 1, 7, 4, 9, 5),
            (11, 7, 0, 0, 2, 1, 7, 4, 9, 5),
            (11, 7, 4, 3, 4, 3, 5, 2, 9, 5),
            (11, 7, 3, 2, 3, 2, 5, 2, 8, 4),
            (11, 7, 0, 0, 0, 0, 5, 2, 3, 1),
            (11, 7, 4, 3, 4, 3, 5, 2, 9, 5),
            (14, 9, 1, 1, 1, 1, 8, 4, 9, 5),
            (17, 11, 0, 0, 0, 0, 11, 6, 9, 5),
            (10, 6, 5, 4, 5, 4, 4, 1, 9, 5),
            (10, 6, 4, 4, 5, 4, 4, 1, 9, 5),
            (7, 6, 4, 4, 8, 4, 1, 1, 9, 5),
            (7, 6, 1, 0, 8, 4, 1, 1, 9, 5),
            (7, 6, 0, 1, 8, 4, 1, 1, 9, 5),
        ];
        if steps.len() != expected_bounds.len() {
            return Err(format!(
                "expected {} checkpoints, got {}",
                expected_bounds.len(),
                steps.len()
            ));
        }
        for (i, (step, exp)) in steps.iter().zip(expected_bounds).enumerate() {
            let b = step.bounds;
            let got = (
                b.columns,
                b.rows,
                b.offset_x,
                b.offset_y,
                b.max_x,
                b.max_y,
                b.client_width,
                b.client_height,
                b.content_width,
                b.content_height,
            );
            if got != exp {
                return Err(format!("step {i}: expected bounds {exp:?}, got {got:?}"));
            }
            let lines: Vec<&str> = step.plain.lines().collect();
            let vp_height = b.rows.saturating_sub(3).max(3);
            if lines.first().copied() != Some("TOP") || lines.last().copied() != Some("BOT") {
                return Err(format!("step {i}: broken top/bottom neighbors {lines:?}"));
            }
            for row in 0..vp_height {
                let line = lines[row + 1];
                let left = format!("L{row}");
                let right = format!("R{row}");
                if !line.starts_with(&left) || !line.ends_with(&right) {
                    return Err(format!(
                        "step {i} row {row}: broken side neighbors in {line:?}"
                    ));
                }
            }
        }
        let step1_row2 = steps[1].plain.lines().nth(3).unwrap();
        if step1_row2 != "L2│ e\u{301}文 │R2" {
            return Err(format!("step 1 row 2 mismatch: {step1_row2:?}"));
        }
        let step7_lines: Vec<&str> = steps[7].plain.lines().collect();
        if step7_lines[1] != "L0 e\u{301}文字ZR0" || step7_lines[3] != "L2 a漢b界R2" {
            return Err(format!("step 7 unbordered mismatch: {step7_lines:?}"));
        }
        let step10_lines: Vec<&str> = steps[10].plain.lines().collect();
        if step10_lines[2] != "L1│界   │R1" || step10_lines[3] != "L2│     │R2" {
            return Err(format!("step 10 shrunk mismatch: {step10_lines:?}"));
        }
        for idx in [18, 19] {
            let mid = steps[idx].plain.lines().nth(2).unwrap();
            if mid != "L1│ │R1" {
                return Err(format!("step {idx} narrow clip mismatch: {mid:?}"));
            }
        }
        Ok(())
    }

    for (interactive, debug) in [(false, true), (true, false)] {
        verify(execute(interactive, debug))?;
    }
    Ok(())
}
