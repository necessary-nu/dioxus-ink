use dioxus_ink::prelude::*;
use std::{
    cell::RefCell,
    io::{self, Write},
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
    time::Duration,
};

#[derive(Clone, Default, PartialEq)]
struct Log(Rc<RefCell<Vec<String>>>);

impl Log {
    fn push(&self, entry: impl Into<String>) {
        self.0.borrow_mut().push(entry.into());
    }

    fn take(&self) -> Vec<String> {
        self.0.take()
    }
}

#[derive(Default)]
struct HooksSnapshot {
    measured: String,
    focus: String,
    stdin: String,
    window: String,
    reader: bool,
    anim: String,
    metrics: bool,
}

fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_array(items: &[String]) -> String {
    let body = items
        .iter()
        .map(|item| json_string(item))
        .collect::<Vec<_>>()
        .join(",");
    format!("[{body}]")
}

fn static_live() -> Element {
    rsx! {
        column {
            {use_static_items(&["a", "b"], |item, _| rsx! { text { key: "{item}", "{item}" } })}
            text { "live" }
        }
    }
}

fn static_only() -> Element {
    use_static_items(
        &["a", "b"],
        |item, _| rsx! { text { key: "{item}", "{item}" } },
    )
}

fn static_blank() -> Element {
    rsx! {
        column {
            {use_static_items(&["a"], |item, _| rsx! { text { key: "{item}", "{item}" } })}
            column { height: 1 }
        }
    }
}

fn static_grow() -> Element {
    let mut items = use_signal(|| vec!["s0"]);
    use_layout_effect(move || {
        if items.peek().len() == 1 {
            items.set(vec!["s0", "s1"]);
        }
    });
    let list = items.read();
    let count = list.len();
    rsx! {
        column {
            {use_static_items(&list, |item, i| rsx! { text { key: "{item}", "{i}:{item}" } })}
            text { "count={count}" }
        }
    }
}

fn static_remove() -> Element {
    let mut show = use_signal(|| true);
    use_layout_effect(move || show.set(false));
    rsx! {
        column {
            if show() {
                {use_static_items(&["gone"], |item, _| rsx! { text { key: "{item}", "{item}" } })}
            }
            text { "live" }
        }
    }
}

#[component]
fn KeyedStatic(label: &'static str) -> Element {
    use_static_items(
        &[label],
        |item, _| rsx! { text { key: "{item}", "{item}" } },
    )
}

fn static_replace() -> Element {
    let mut rev = use_signal(|| 0u8);
    use_layout_effect(move || rev.set(1));
    let current = rev();
    let label = if current == 0 { "g0" } else { "g1" };
    rsx! {
        column {
            for group in [current] {
                KeyedStatic { key: "{group}", label }
            }
            text { "gen={current}" }
        }
    }
}

fn hooks_scene(slot: Rc<RefCell<HooksSnapshot>>) -> Element {
    let app = use_app();
    let stdin = use_stdin();
    let stdout = use_stdout();
    let stderr = use_stderr();
    let focus = use_focus(FocusOptions::default().id("a").auto_focus(true));
    let manager = use_focus_manager();
    let (win_cols, win_rows) = use_window_size();
    let reader = use_is_screen_reader_enabled();
    let anim = use_animation(Duration::from_millis(50), true);
    let box_ref = use_box_ref();
    let reactive = use_box_metrics(box_ref);
    use_cursor(Some((2, 1)));
    use_input(true, |_| {});
    use_paste(true, |_| {});

    app.exit(Ok(7));
    let mut flush = app.wait_until_render_flush();
    assert_eq!(
        Pin::new(&mut flush).poll(&mut Context::from_waker(Waker::noop())),
        Poll::Ready(())
    );
    stdout.write("NO_OUT");
    stderr.write("NO_ERR");
    let raw_ok = stdin.set_raw_mode(true).is_ok() && stdin.set_raw_mode(false).is_ok();
    let _ = manager.focus("a");
    manager.focus_next();
    manager.focus_previous();
    manager.set_enabled(false);

    let measured_slot = slot.clone();
    use_layout_effect(move || {
        let m = measure_element(box_ref);
        measured_slot.borrow_mut().measured = format!(
            "{}x{}:{}x{}",
            m.width, m.height, m.client_width, m.client_height
        );
    });
    use_effect(move || {
        anim.reset();
    });

    let mut state = slot.borrow_mut();
    state.focus = format!(
        "{}:{}",
        focus.is_focused,
        manager.focused_id().as_deref().unwrap_or("none")
    );
    state.stdin = format!("{}:{raw_ok}", stdin.is_raw_mode_supported());
    state.window = format!("{win_cols}x{win_rows}");
    state.reader = reader;
    state.anim = format!(
        "{}:{}:{}",
        anim.frame,
        anim.time.as_millis(),
        anim.delta.as_millis()
    );
    state.metrics = reactive.is_some();

    rsx! { row { box_ref, width: 10, height: 2, text { "hi" } } }
}

fn chained_layout() -> Element {
    let mut n = use_signal(|| 0u8);
    use_layout_effect(move || {
        let current = n();
        if current < 2 {
            n.set(current + 1);
        }
    });
    rsx! { text { "n={n}" } }
}

#[component]
fn OrderChild(name: &'static str, log: Log) -> Element {
    let mount_log = log.clone();
    use_layout_effect(move || {
        mount_log.push(format!("{name}-mount"));
        let clean_log = mount_log.clone();
        LayoutCleanup::from(move || clean_log.push(format!("{name}-clean")))
    });
    rsx! { text { "{name}" } }
}

fn order_parent(log: Log) -> Element {
    let mount_log = log.clone();
    use_layout_effect(move || {
        mount_log.push("parent-mount");
        let clean_log = mount_log.clone();
        LayoutCleanup::from(move || clean_log.push("parent-clean"))
    });
    rsx! {
        row {
            OrderChild { name: "a", log: log.clone() }
            OrderChild { name: "b", log }
        }
    }
}

fn effect_only() -> Element {
    let mut val = use_signal(|| "initial");
    use_effect(move || val.set("effect"));
    rsx! { text { "{val}" } }
}

fn noop_layout_plus_effect() -> Element {
    let mut val = use_signal(|| "init");
    use_layout_effect(|| {});
    use_effect(move || val.set("eff"));
    rsx! { text { "{val}" } }
}

fn layout_plus_deferred() -> Element {
    let mut a = use_signal(|| "init");
    let mut b = use_signal(|| "wait");
    use_layout_effect(move || a.set("synced"));
    use_effect(move || {
        spawn(async move {
            std::future::pending::<()>().await;
            b.set("late");
        });
    });
    rsx! { text { "{a}/{b}" } }
}

#[component]
fn RenderSibling(log: Log) -> Element {
    let mount_log = log.clone();
    use_layout_effect(move || {
        mount_log.push("sib-mount");
        let clean_log = mount_log.clone();
        LayoutCleanup::from(move || clean_log.push("sib-clean"))
    });
    rsx! { text { "sib" } }
}

#[component]
fn RenderBoom() -> Element {
    Err(io::Error::other("render boom").into())
}

fn render_err_scene(log: Log) -> Element {
    rsx! {
        row {
            RenderSibling { log }
            RenderBoom {}
        }
    }
}

#[component]
fn LayoutPeer(name: &'static str, log: Log) -> Element {
    let mount_log = log.clone();
    use_layout_effect(move || {
        mount_log.push(format!("{name}-mount"));
        let clean_log = mount_log.clone();
        LayoutCleanup::from(move || clean_log.push(format!("{name}-clean")))
    });
    rsx! { text { "{name}" } }
}

#[component]
fn LayoutBoom(log: Log) -> Element {
    use_layout_effect(move || -> io::Result<()> {
        log.push("boom-mount");
        Err(io::Error::other("layout boom"))
    });
    rsx! { text { "boom" } }
}

fn layout_err_scene(log: Log) -> Element {
    rsx! {
        row {
            LayoutPeer { name: "first", log: log.clone() }
            LayoutBoom { log: log.clone() }
            LayoutPeer { name: "third", log }
        }
    }
}

#[component]
fn NestingPeer(log: Log) -> Element {
    let mount_log = log.clone();
    use_layout_effect(move || {
        mount_log.push("mount");
        let clean_log = mount_log.clone();
        LayoutCleanup::from(move || clean_log.push("clean"))
    });
    rsx! { text { "ok" } }
}

fn nesting_err_scene(log: Log) -> Element {
    rsx! {
        row {
            NestingPeer { log }
            "raw"
        }
    }
}

fn boundary_scene() -> Element {
    rsx! {
        ErrorBoundary {
            handle_error: |_| rsx! { text { "caught" } },
            RenderBoom {}
        }
    }
}

pub(super) fn run() -> io::Result<()> {
    let hooks_slot = Rc::new(RefCell::new(HooksSnapshot::default()));
    let hooks_output = try_render_dom_to_string(
        VirtualDom::new_with_props(hooks_scene, hooks_slot.clone()),
        30,
    )?;
    let hooks = hooks_slot.borrow();

    let order_log = Log::default();
    let order_output = try_render_dom_to_string(
        VirtualDom::new_with_props(order_parent, order_log.clone()),
        20,
    )?;

    let render_err_log = Log::default();
    let render_err = match try_render_dom_to_string(
        VirtualDom::new_with_props(render_err_scene, render_err_log.clone()),
        20,
    ) {
        Ok(_) => "no-error".to_owned(),
        Err(error) => error.to_string(),
    };

    let layout_err_log = Log::default();
    let layout_err = match try_render_dom_to_string(
        VirtualDom::new_with_props(layout_err_scene, layout_err_log.clone()),
        20,
    ) {
        Ok(_) => "no-error".to_owned(),
        Err(error) => error.to_string(),
    };

    let nesting_log = Log::default();
    let nesting_err = match try_render_dom_to_string(
        VirtualDom::new_with_props(nesting_err_scene, nesting_log.clone()),
        20,
    ) {
        Ok(_) => "no-error".to_owned(),
        Err(error) => error.to_string(),
    };

    let json = format!(
        concat!(
            "{{",
            "\"staticLive\":{},",
            "\"staticOnly\":{},",
            "\"staticBlank\":{},",
            "\"staticGrow\":{},",
            "\"staticRemove\":{},",
            "\"staticReplace\":{},",
            "\"hooksOutput\":{},",
            "\"hooks\":{{",
            "\"focus\":{},",
            "\"stdin\":{},",
            "\"window\":{},",
            "\"reader\":{},",
            "\"anim\":{},",
            "\"metrics\":{},",
            "\"measured\":{}",
            "}},",
            "\"chainedLayout\":{},",
            "\"orderOutput\":{},",
            "\"orderLog\":{},",
            "\"effectOnly\":{},",
            "\"noopLayoutPlusEffect\":{},",
            "\"layoutPlusDeferred\":{},",
            "\"renderErr\":{},",
            "\"renderErrLog\":{},",
            "\"layoutErr\":{},",
            "\"layoutErrLog\":{},",
            "\"nestingErr\":{},",
            "\"nestingLog\":{},",
            "\"boundary\":{}",
            "}}"
        ),
        json_string(&render_to_string(static_live, 20)),
        json_string(&render_to_string(static_only, 20)),
        json_string(&render_to_string(static_blank, 20)),
        json_string(&render_to_string(static_grow, 20)),
        json_string(&render_to_string(static_remove, 20)),
        json_string(&render_to_string(static_replace, 20)),
        json_string(&hooks_output),
        json_string(&hooks.focus),
        json_string(&hooks.stdin),
        json_string(&hooks.window),
        hooks.reader,
        json_string(&hooks.anim),
        hooks.metrics,
        json_string(&hooks.measured),
        json_string(&render_to_string(chained_layout, 20)),
        json_string(&order_output),
        json_array(&order_log.take()),
        json_string(&render_to_string(effect_only, 20)),
        json_string(&render_to_string(noop_layout_plus_effect, 20)),
        json_string(&render_to_string(layout_plus_deferred, 20)),
        json_string(&render_err),
        json_array(&render_err_log.take()),
        json_string(&layout_err),
        json_array(&layout_err_log.take()),
        json_string(&nesting_err),
        json_array(&nesting_log.take()),
        json_string(&render_to_string(boundary_scene, 20)),
    );
    io::stdout().write_all(json.as_bytes())
}
