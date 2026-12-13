use dioxus_tui::{LineTransform, prelude::*, runtime::run_with_options};
use dioxus_vdom::AttributeValue;
use std::{
    io::{self, Write},
    time::Duration,
};

fn components() -> Element {
    fn number(s: &str, n: usize) -> String {
        format!("{n}-{s}")
    }
    rsx! {
        column {
            row { text { "a" text { "b" } } spacer {} text { "end" } }
            transform { transform_line: AttributeValue::any_value(number as LineTransform),
                "line" newline { count: 2 } "end"
            }
        }
    }
}

fn flex() -> Element {
    rsx! {
        row { padding_x: 1, gap: 1, height: 3, align_items: "center",
            row { width: "50%", justify_content: "center", text { "a" } }
            row { margin_left: 1, flex_grow: 1, justify_content: "flex-end", text { "b" } }
        }
    }
}

fn position() -> Element {
    rsx! {
        row { flex_direction: "row-reverse", flex_wrap: "wrap", gap: 1,
            for name in ["one","two","three"] {
                row { key: "{name}", width: 7, text { "{name}" } }
            }
            text { display: "none", "hidden" }
            row { position: "absolute", left: 0, top: 1, text { "+" } }
        }
    }
}

fn insets() -> io::Result<()> {
    fn panel(initial: usize) -> Element {
        let mut step = use_signal(|| initial);
        use_input(true, move |_| step += 1);
        let position = ["static", "relative"].get(step()).copied();
        let inset = (step() < 3).then_some(1);
        rsx! {
            row { border_style: "single", height: 7,
                row { key: "panel", position, margin_left: 3, margin_top: 1,
                    width: (step() < 2).then_some(5), height: (step() < 2).then_some(3),
                    left: inset, top: inset, text { "O" }
                    row { position: "absolute", left: 1, top: 1, text { "+" } }
                }
            }
        }
    }
    fn snapshot(r: &Renderer<io::Sink>) -> String {
        let panel = r.tree[r.tree.roots()[0]].children[0];
        let mut result = String::new();
        for id in [panel, r.tree[panel].children[1]] {
            let m = r.frame.measure(id).unwrap();
            result.push_str(&format!("{} {} {} {}\n", m.x, m.y, m.width, m.height));
        }
        result + &r.frame.plain()
    }
    let mount = |step| {
        Renderer::mount(
            VirtualDom::new_with_props(panel, step),
            io::sink(),
            Options {
                columns: 20,
                ..Default::default()
            },
        )
    };
    let mut live = mount(0)?;
    for step in 0..4 {
        if step > 0 {
            live.input(Input::Key(Key::press(KeyCode::Enter)))?;
        }
        let updated = snapshot(&live);
        let fresh = mount(step)?;
        assert_eq!(updated, snapshot(&fresh), "style removal at step {step}");
        println!("{updated}");
        fresh.unmount()?;
    }
    live.unmount()?;
    Ok(())
}

fn scroll() -> Element {
    rsx! {
        row { width: 6, height: 1, overflow: "hidden", content_offset_x: 2, content_offset_y: 1,
            column { flex_shrink: 0, width: 8, text { "top\nA界bcdef" } }
        }
    }
}

fn wrap() -> Element {
    rsx! {
        column {
            text { "界 e" text { "\u{301}" } " test" }
            text { wrap: "hard", "a bcdefgh\nsecond" }
        }
    }
}

fn custom() -> io::Result<()> {
    fn panels() -> Element {
        let parts = BorderStyle {
            top_left: "AA",
            top: "ab",
            top_right: "TT",
            right: "rt",
            bottom_right: "RB",
            bottom: "=-",
            bottom_left: "BL",
            left: "lt",
        };
        rsx! {
            column {
                row { border_style: parts.clone(), width: 5, height: 4, text { "x" } }
                row { border_style: parts.clone(), width: 5, height: 4, border_left: false, border_bottom: false, text { "x" } }
                row { border_style: parts.clone(), width: 2, height: 4, text { "x" } }
                row { border_style: parts, width: 4, height: 4, border_right: false, border_top: false, text { "x" } }
            }
        }
    }
    let mut bytes = vec![];
    let r = Renderer::mount(
        VirtualDom::new(panels),
        &mut bytes,
        Options {
            columns: 20,
            ..Default::default()
        },
    )?;
    for &id in &r.tree[r.tree.roots()[0]].children {
        let m = r.frame.measure(id).unwrap();
        println!(
            "{} {} {} {}",
            m.width, m.height, m.client_width, m.client_height
        );
    }
    r.unmount()?;
    io::stdout().write_all(&bytes)
}

fn truncate() -> Element {
    rsx! {
        column {
            for mode in ["truncate-start","truncate-middle","truncate-end","truncate"] {
                text { key: "{mode}", wrap: mode, "abcdefgh\n1234567" }
            }
        }
    }
}

fn borders() -> Element {
    rsx! {
        column {
            for style in ["single","round","double","bold","singleDouble","doubleSingle","classic","arrow"] {
                row { key: "{style}", border_style: style, border_color: "red", border_bottom: false, text { "x" } }
            }
        }
    }
}

fn border_colors() -> Element {
    let mut step = use_signal(|| 0u8);
    use_input(true, move |_| step += 1);
    let stage = step();
    let sides = (1..=3).contains(&stage);
    rsx! {
        row {
            width: 5, height: 3, border_style: "single",
            border_color: "cyan", border_background_color: "magenta", border_dim_color: stage != 2,
            border_top_color: sides.then_some("red"),
            border_right_color: sides.then_some("yellow"),
            border_bottom_color: sides.then_some("green"),
            border_left_color: sides.then_some("blue"),
            border_top_background_color: sides.then_some("blue"),
            border_right_background_color: sides.then_some("red"),
            border_bottom_background_color: sides.then_some("yellow"),
            border_left_background_color: sides.then_some("green"),
            border_top_dim_color: sides.then_some(stage == 2),
            border_right_dim_color: sides.then_some(stage >= 2),
            border_bottom_dim_color: sides.then_some(stage >= 2),
            border_left_dim_color: sides.then_some(stage == 2),
            text { "x" }
        }
    }
}

// [spec:dtui:req:ink.layout.border-colors]
fn border_frames(mut observe: impl FnMut(&dioxus_tui::Frame)) -> io::Result<()> {
    let mut view = Renderer::mount(
        VirtualDom::new(border_colors),
        io::sink(),
        Options {
            columns: 20,
            ..Options::default()
        },
    )?;
    observe(&view.frame);
    for _ in 1..=4 {
        view.input(Input::Key(Key::press(KeyCode::Enter)))?;
        observe(&view.frame);
    }
    view.unmount()?;
    Ok(())
}

// [spec:dtui:req:ink.layout.border-colors/test]
#[test]
fn border_overrides_restore_global_colors() -> Result<(), String> {
    struct Snapshots {
        styles: Vec<Vec<dioxus_tui::TextStyle>>,
    }

    fn capture(points: &[(usize, usize)]) -> Snapshots {
        let mut styles = Vec::new();
        border_frames(|frame| {
            styles.push(
                points
                    .iter()
                    .map(|&(x, y)| frame.rows[y][x].style.clone())
                    .collect(),
            );
        })
        .unwrap();
        Snapshots { styles }
    }

    fn verify(Snapshots { styles }: Snapshots) -> Result<(), String> {
        if styles.len() != 5 {
            return Err(format!("expected five border states, got {}", styles.len()));
        }
        let sides = [
            ("red", "blue"),
            ("yellow", "red"),
            ("green", "yellow"),
            ("blue", "green"),
        ];
        for (stage, frame) in styles.iter().enumerate() {
            if frame.len() != 8 {
                return Err(format!(
                    "stage {stage} expected four sides and four corners"
                ));
            }
            for (style, side) in frame.iter().zip([0, 0, 0, 1, 2, 2, 2, 3]) {
                let (fg, bg) = if stage == 0 || stage == 4 {
                    ("cyan", "magenta")
                } else {
                    sides[side]
                };
                let dim = match stage {
                    1 => false,
                    3 => side == 1 || side == 2,
                    _ => true,
                };
                if style.color.as_deref() != Some(fg)
                    || style.background.as_deref() != Some(bg)
                    || style.dim != dim
                {
                    return Err(format!("stage {stage}, side {side} got {style:?}"));
                }
            }
        }
        Ok(())
    }

    verify(capture(&[
        (0, 0),
        (2, 0),
        (4, 0),
        (4, 1),
        (4, 2),
        (2, 2),
        (0, 2),
        (0, 1),
    ]))
}

fn spans() -> Element {
    rsx! {
        text { color: "red", bold: true, "R"
            text { color: "blue", underline: true, background_color: "yellow", "B" }
            text { italic: true, strikethrough: true, dim_color: true, inverse: true, "I" }
        }
    }
}

fn jobs() -> Element {
    let mut count = use_signal(|| 1);
    let mut revision = use_signal(|| 1);
    use_input(true, move |key| {
        if key.code == KeyCode::Enter {
            count += 1;
            revision.set(count());
        } else {
            revision.set(0);
        }
    });
    use_cursor(Some((2, 0)));
    rsx! {
        permanent {
            for i in 0..count() { text { key: "{i}", "job{i}" } }
        }
        text { "count={revision}" }
    }
}

fn accessible() -> Element {
    let reader = use_is_screen_reader_enabled();
    rsx! {
        row { aria_role: "checkbox", aria_state: "checked",
            text { aria_label: "accept", "✓" }
            text { aria_hidden: reader, "extra" }
        }
    }
}

fn reader_modes() -> io::Result<()> {
    fn mode() -> Element {
        let flag = use_is_screen_reader_enabled();
        rsx! { text { aria_label: "spoken {flag}", "visual {flag}" } }
    }
    let defaults = Options {
        columns: 20,
        ..Options::default()
    };
    for options in [
        defaults,
        Options {
            screen_reader: true,
            ..defaults
        },
        Options {
            screen_reader: false,
            ..defaults
        },
    ] {
        Renderer::mount(VirtualDom::new(mode), io::stdout(), options)?.unmount()?;
    }
    print!("{}", render_to_string(mode, 20));
    io::stdout().flush()
}

fn measured() -> Element {
    let size = use_box_metrics("box").unwrap_or_default();
    rsx! {
        column {
            row { id: "box", margin_left: 1, border_style: "single", width: "50%", padding_x: 1, text { "box" } }
            text { "{size.width} {size.height} {size.client_width} {size.client_height}" }
        }
    }
}

fn window() -> io::Result<()> {
    fn dimensions() -> Element {
        let (columns, rows) = use_window_size();
        rsx! { text { "{columns}x{rows}" } }
    }
    let mut renderer = Renderer::mount(
        VirtualDom::new(dimensions),
        io::sink(),
        Options {
            columns: 0,
            rows: 0,
            ..Default::default()
        },
    )?;
    let mut sizes = vec![renderer.frame.plain()];
    for (columns, rows) in [(61, 13), (0, 12), (23, 0), (0, 0), (44, 23), (44, 24)] {
        renderer.resize(columns, rows)?;
        sizes.push(renderer.frame.plain());
    }
    renderer.unmount()?;
    print!("{}", sizes.join("|"));
    Ok(())
}

fn metrics() -> io::Result<()> {
    let mut r = Renderer::mount(
        VirtualDom::new(measured),
        io::sink(),
        Options {
            columns: 20,
            ..Default::default()
        },
    )?;
    r.render()?;
    let node = r.tree[r.tree.roots()[0]].children[0];
    let b = r.frame.measure(node).unwrap();
    print!(
        "{} {} {} {} {} {}\n{}",
        b.x,
        b.y,
        b.width,
        b.height,
        b.client_width,
        b.client_height,
        r.frame.plain()
    );
    r.unmount()?;
    Ok(())
}

fn focused() -> Element {
    let mut visible = use_signal(|| true);
    let focus = use_focus_manager();
    let manager = focus.clone();
    use_input(true, move |key| match key.code {
        KeyCode::Char('d') => manager.set_enabled(false),
        KeyCode::Char('e') => manager.set_enabled(true),
        KeyCode::Char('a') => {
            manager.focus("a");
        }
        KeyCode::Char('x') => visible.set(false),
        _ => {}
    });
    let _a = use_focus("a", true, true);
    let _b = use_focus("b", false, false);
    let current = focus.focused_id().unwrap_or_else(|| "-".into());
    rsx! {
        if visible() { Last {} }
        text { "{current}" }
    }
}

#[component]
fn Last() -> Element {
    use_focus("c", true, false);
    rsx! {}
}

fn focus() -> io::Result<()> {
    let mut r = Renderer::mount(VirtualDom::new(focused), io::sink(), Options::default())?;
    print!("{}", r.frame.plain());
    for ch in ['>', '<', 'd', '>', 'e', '<', '>', 'x', 'a'] {
        let mut k = Key::press(match ch {
            '>' | '<' => KeyCode::Tab,
            _ => KeyCode::Char(ch),
        });
        k.shift = ch == '<';
        r.input(Input::Key(k))?;
        r.render()?;
        print!("{}", r.frame.plain());
    }
    Ok(())
}

fn revisions() -> Element {
    let mut revision = use_signal(|| 0usize);
    use_input(true, move |_| revision += 1);
    let step = revision();
    use_cursor(Some((if step == 0 { 0 } else { 3 }, 0)));
    let suffix = if step < 3 { "long" } else { "x" };
    let color = if step < 4 { "green" } else { "blue" };
    let accent = if step < 5 { "a" } else { "a\u{301}" };
    rsx! {
        column {
            text { "steady" }
            text { color: "{color}", "界 😀 {suffix}" }
            text { "next {accent}" }
            if step < 6 || step == 7 {
                text { "tail" }
            }
        }
    }
}

fn incremental() -> io::Result<()> {
    let options = Options {
        interactive: true,
        incremental: true,
        columns: 20,
        ..Default::default()
    };
    let mut r = Renderer::mount(VirtualDom::new(revisions), io::stdout(), options)?;
    for _ in 1..=7 {
        print!("\0");
        r.input(Input::Key(Key::press(KeyCode::Enter)))?;
    }
    print!("\0");
    r.unmount()?;
    Ok(())
}

fn keys() -> Element {
    use_input(false, |_| print!("inactive"));
    use_input(true, |key| {
        if let KeyCode::Char(c) = key.code {
            print!("{c} {:?} {} {}|", key.kind, key.ctrl, key.shift);
        }
    });
    use_paste(true, |s| print!("paste {s}|"));
    rsx! {}
}

fn kitty() -> io::Result<()> {
    for flags in [
        None,
        Some(KittyFlags::empty()),
        Some(KittyFlags::DISAMBIGUATE_ESCAPE_CODES),
        Some(KittyFlags::REPORT_EVENT_TYPES),
        Some(KittyFlags::REPORT_ALTERNATE_KEYS),
        Some(KittyFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES),
        Some(KittyFlags::REPORT_ASSOCIATED_TEXT),
        Some(
            KittyFlags::DISAMBIGUATE_ESCAPE_CODES
                | KittyFlags::REPORT_EVENT_TYPES
                | KittyFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES,
        ),
        Some(KittyFlags::all()),
    ] {
        live("kitty", flags)?;
        print!("\0");
    }
    let modifiers = [
        KittyModifiers::SHIFT,
        KittyModifiers::ALT,
        KittyModifiers::CTRL,
        KittyModifiers::SUPER,
        KittyModifiers::HYPER,
        KittyModifiers::META,
        KittyModifiers::CAPS_LOCK,
        KittyModifiers::NUM_LOCK,
    ];
    for parameter in [1, 2, 3, 5, 9, 17, 33, 65, 129, 256] {
        let mask = KittyModifiers::from_parameter(parameter).unwrap();
        let fields = modifiers.map(|flag| if mask.contains(flag) { '1' } else { '0' });
        println!("{parameter}={}", fields.into_iter().collect::<String>());
    }
    Ok(())
}

fn key_trace() -> io::Result<()> {
    let mut r = Renderer::mount(
        VirtualDom::new(keys),
        io::sink(),
        Options {
            exit_on_ctrl_c: false,
            ..Default::default()
        },
    )?;
    for (ch, kind) in [
        ('A', KeyKind::Press),
        ('c', KeyKind::Press),
        ('a', KeyKind::Repeat),
        ('a', KeyKind::Release),
    ] {
        let mut key = Key::press(KeyCode::Char(ch));
        key.kind = kind;
        key.ctrl = ch == 'c' || kind == KeyKind::Repeat;
        key.shift = ch == 'A';
        r.input(Input::Key(key))?;
    }
    r.input(Input::Paste("xy\nz".into()))
}

fn interactive() -> Element {
    let (width, height) = use_window_size();
    let mut label = use_signal(|| "ready".to_string());
    let app = use_app();
    use_input(true, move |k| match k.code {
        KeyCode::Char('q') => app.exit(Ok(0)),
        KeyCode::Enter => label.set("enter".into()),
        KeyCode::Char('a') if k.ctrl => label.set(format!("{:?}", k.kind).to_lowercase()),
        _ => {}
    });
    use_paste(true, move |s| label.set(s));
    rsx! {text { "{label}-{width}x{height}" }}
}

fn clock() -> Element {
    let mut interval = use_signal(|| Some(50.));
    let mut active = use_signal(|| true);
    let sample = use_animation(interval(), active());
    use_paste(true, move |command| match command.as_str() {
        "pause" => active.set(false),
        "resume" => active.set(true),
        "reset" => sample.reset(),
        "ms=default" => interval.set(None),
        other => interval.set(Some(other.strip_prefix("ms=").unwrap().parse().unwrap())),
    });
    let frame = sample.frame;
    let (time, delta) = (sample.time.as_millis(), sample.delta.as_millis());
    rsx! {text { "{frame}:{time}:{delta}" }}
}

fn ticks() -> io::Result<()> {
    let (paced, unthrottled) = include_str!("clock.txt").split_once("\n\n").unwrap();
    for (steps, debug) in [(paced, false), (unthrottled, true)] {
        let mut r = Renderer::mount(
            VirtualDom::new(clock),
            io::sink(),
            Options {
                max_fps: 20,
                debug,
                ..Default::default()
            },
        )?;
        for step in steps.split_whitespace() {
            if let Ok(ms) = step.parse::<u64>() {
                r.tick(Duration::from_millis(ms))?;
            } else {
                r.input(Input::Paste(step.into()))?;
            }
            println!("{step} {}", r.frame.plain());
        }
    }
    Ok(())
}

fn live(name: &str, flags: Option<KittyFlags>) -> io::Result<()> {
    let mut options = Options {
        interactive: matches!(name, "inline" | "alternate" | "kitty"),
        alternate_screen: name == "alternate",
        kitty_keyboard: name == "kitty",
        incremental: true,
        debug: name == "debug",
        screen_reader: name == "accessibility",
        columns: 20,
        ..Default::default()
    };
    if let Some(flags) = flags {
        options.kitty_flags = flags;
    }
    let app = if name == "accessibility" {
        accessible
    } else {
        jobs as fn() -> Element
    };
    let mut r = Renderer::mount(VirtualDom::new(app), io::stdout(), options)?;
    let checkpoint = || {
        if matches!(name, "inline" | "alternate") {
            print!("\0");
        }
    };
    checkpoint();
    if name == "alternate" {
        r.suspend(checkpoint)?;
    }
    if name == "inline" {
        r.clear()?;
        checkpoint();
        r.render()?;
    }
    checkpoint();
    if name == "inline" {
        r.input(Input::Key(Key::press(KeyCode::Up)))?;
        checkpoint();
    }
    if name != "accessibility" {
        r.input(Input::Key(Key::press(KeyCode::Enter)))?;
    }
    checkpoint();
    r.unmount()?;
    Ok(())
}

pub fn run(name: &str) -> io::Result<()> {
    let (app, cols): (fn() -> Element, usize) = match name {
        "components" => (components, 16),
        "static-items" => return super::static_items::run(),
        "children" => return super::children::run(),
        "flex" => (flex, 16),
        "position" => (position, 16),
        "insets" => return insets(),
        "scroll" => (scroll, 8),
        "custom" => return custom(),
        "wrap" => (wrap, 6),
        "truncate" => (truncate, 6),
        "depth" => (super::colors::depth, 12),
        "borders" => (borders, 6),
        "spans" => (spans, 6),
        "border-colors" => {
            let mut rows = Vec::new();
            border_frames(|frame| rows.extend(frame.lines(true)))?;
            print!("{}", rows.join("\n"));
            return io::stdout().flush();
        }
        "metrics" => return metrics(),
        "refs" => return crate::refs::run(),
        "window" => return window(),
        "focus" => return focus(),
        "keys" => return key_trace(),
        "kitty" => return kitty(),
        "clock" => return ticks(),
        "render" => return render_metrics(),
        "host-mode" => return host_mode(),
        "initial-streams" => return super::initial_streams::run(),
        "streams" => return streams(),
        "incremental" => return incremental(),
        "exit" => return exits(),
        "suspense" => return suspense(),
        "tty" => {
            run_with_options(
                interactive,
                Options {
                    columns: 0,
                    rows: 0,
                    interactive: true,
                    ..Default::default()
                },
            )?;
            return Ok(());
        }
        "reader-mode" => return reader_modes(),
        "static" | "inline" | "alternate" | "debug" | "accessibility" => {
            return live(name, None);
        }
        _ => return Err(io::Error::other(format!("unknown scene {name}"))),
    };
    if matches!(name, "borders" | "spans") {
        let mut tree = TerminalTree::default();
        VirtualDom::new(app).rebuild(&mut tree);
        print!("{}", tree.layout(cols, 100).lines(true).join("\n"));
    } else {
        print!("{}", render_to_string(app, cols));
    }
    io::stdout().flush()
}

fn logging() -> Element {
    let app = use_app();
    use_input(true, move |_| {
        app.log("notice");
        app.log_error("warning");
    });
    rsx! {text { "live" }}
}

fn host_mode() -> io::Result<()> {
    fn ready() -> Element {
        use_app().exit(Ok(0));
        rsx! { text { "ready" } }
    }
    match std::env::args().nth(2).as_deref() {
        Some("auto") => dioxus_tui::runtime::run(ready)?,
        Some(mode @ ("on" | "off")) => run_with_options(
            ready,
            Options {
                interactive: mode == "on",
                ..Default::default()
            },
        )?,
        _ => return Err(io::Error::other("expected auto, on or off")),
    };
    Ok(())
}

fn streams() -> io::Result<()> {
    let mut output = vec![];
    let mut r = Renderer::mount(VirtualDom::new(logging), &mut output, Options::default())?;
    r.set_stderr(io::stdout());
    r.input(Input::Key(Key::press(KeyCode::Enter)))?;
    r.unmount()?;
    io::stdout().write_all(&output)
}

fn render_metrics() -> io::Result<()> {
    use std::sync::atomic::{AtomicBool, Ordering};
    static WRITTEN: AtomicBool = AtomicBool::new(false);
    static CALLBACK: AtomicBool = AtomicBool::new(false);
    struct Monitor;
    impl Write for Monitor {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            if data.windows(4).any(|s| s == b"live") {
                WRITTEN.store(true, Ordering::SeqCst);
            }
            Ok(data.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let opts = Options {
        interactive: true,
        on_render: Some(|d| {
            CALLBACK.store(
                WRITTEN.load(Ordering::SeqCst) && d.as_secs_f64().is_finite(),
                Ordering::SeqCst,
            );
        }),
        ..Default::default()
    };
    let r = Renderer::mount(VirtualDom::new(logging), Monitor, opts)?;
    print!("{}", CALLBACK.load(Ordering::SeqCst));
    r.unmount()?;
    Ok(())
}

fn exits() -> io::Result<()> {
    fn request() -> Element {
        let app = use_app();
        use_input(true, move |key| {
            if key.code == KeyCode::Enter {
                app.exit(Ok(7));
            } else {
                app.exit(Err(io::Error::other("cancelled")));
            }
        });
        rsx! {text { "live" }}
    }
    for key in [KeyCode::Enter, KeyCode::Escape] {
        let mut bytes = vec![];
        let mut r = Renderer::mount(
            VirtualDom::new(request),
            &mut bytes,
            Options {
                interactive: true,
                ..Default::default()
            },
        )?;
        r.input(Input::Key(Key::press(key)))?;
        if !r.exited() {
            return Err(io::Error::other("missing exit"));
        }
        let result = match r.unmount() {
            Ok(code) => code.to_string(),
            Err(e) => e.to_string(),
        };
        println!("{result} {}", bytes.ends_with(b"\x1b[?25h"));
    }
    Ok(())
}

#[component]
fn Delayed() -> Element {
    let mut ready = use_signal(|| false);
    if !ready() {
        suspend(spawn(async move { ready.set(true) }))?;
    }
    rsx! {text { "resolved" }}
}

fn suspense() -> io::Result<()> {
    fn loading() -> Element {
        rsx! {
            SuspenseBoundary {
                fallback: |_| rsx!{ text { "pending" } },
                Delayed {}
            }
        }
    }
    let mut dom = VirtualDom::new(loading);
    let mut tree = TerminalTree::default();
    dom.rebuild(&mut tree);
    println!("{}", tree.layout(20, 4).plain());
    dom.render_immediate(&mut tree);
    println!("{}", tree.layout(20, 4).plain());
    Ok(())
}
