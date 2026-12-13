use dioxus_ink::prelude::*;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    io::{self, Write},
    rc::Rc,
};

const EXPLICIT: &[&str] = &["exp", "dup", "idle", "alt", "p", "c"];

#[derive(Clone, PartialEq)]
struct ItemSpec {
    key: &'static str,
    name: &'static str,
    id: Option<&'static str>,
    active: bool,
    auto_focus: bool,
}

impl ItemSpec {
    const fn new(
        key: &'static str,
        name: &'static str,
        id: Option<&'static str>,
        active: bool,
        auto_focus: bool,
    ) -> Self {
        Self {
            key,
            name,
            id,
            active,
            auto_focus,
        }
    }
}

fn reversed_items(
    idle_active: bool,
    exp_key: &'static str,
    exp_auto: bool,
    g1: Option<(Option<&'static str>, bool, bool)>,
) -> Vec<ItemSpec> {
    let mut items = vec![
        ItemSpec::new("d2", "d2", Some("dup"), true, false),
        ItemSpec::new("idle", "idle", Some("idle"), idle_active, true),
        ItemSpec::new("d1", "d1", Some("dup"), true, false),
        ItemSpec::new(exp_key, "exp", Some("exp"), true, exp_auto),
    ];
    if let Some((id, active, auto_focus)) = g1 {
        items.push(ItemSpec::new("g1", "g1", id, active, auto_focus));
    }
    items
}

#[derive(Default, Clone)]
struct Shared {
    handles: Rc<RefCell<BTreeMap<&'static str, Focus>>>,
}

#[derive(Default)]
struct Normalizer {
    generated: BTreeMap<String, String>,
}

impl Normalizer {
    fn format(&mut self, id: Option<String>) -> String {
        let Some(id) = id else {
            return "-".into();
        };
        if EXPLICIT.contains(&id.as_str()) {
            return id;
        }
        let next = self.generated.len();
        self.generated
            .entry(id)
            .or_insert_with(|| format!("gen{next}"))
            .clone()
    }
}

#[component]
fn Target(
    key_id: &'static str,
    id: Option<&'static str>,
    active: bool,
    auto_focus: bool,
) -> Element {
    let shared = use_context::<Shared>();
    let mut options = FocusOptions::default()
        .active(active)
        .auto_focus(auto_focus);
    if let Some(id) = id {
        options = options.id(id);
    }
    let result = use_focus(options);
    shared.handles.borrow_mut().insert(key_id, result);
    let cleanup = shared.handles.clone();
    use_drop(move || {
        cleanup.borrow_mut().remove(key_id);
    });
    rsx! {}
}

fn main_app() -> Element {
    let items = use_context::<Signal<Vec<ItemSpec>>>();
    let _manager = use_focus_manager();
    rsx! {
        for item in items.read().iter() {
            Target {
                key: "{item.key}",
                key_id: item.key,
                id: item.id,
                active: item.active,
                auto_focus: item.auto_focus,
            }
        }
    }
}

fn run_main(supported: bool) -> io::Result<String> {
    let raw = Rc::new(RefCell::new(Vec::<String>::new()));
    let stream = if supported {
        let log = raw.clone();
        InputStream::with_raw_mode(io::empty(), move |enabled| {
            log.borrow_mut()
                .push(if enabled { "on" } else { "off" }.into());
            Ok(())
        })
    } else {
        InputStream::from(io::empty())
    };

    let initial = vec![
        ItemSpec::new("g1", "g1", None, true, true),
        ItemSpec::new("exp", "exp", Some("exp"), true, false),
        ItemSpec::new("d1", "d1", Some("dup"), true, false),
        ItemSpec::new("idle", "idle", Some("idle"), false, true),
        ItemSpec::new("d2", "d2", Some("dup"), true, false),
    ];

    let shared = Shared::default();
    let dom = VirtualDom::new(main_app);
    dom.provide_root_context(shared.clone());
    let items_signal = dom.in_scope(ScopeId::ROOT, || {
        Signal::new_in_scope(initial.clone(), ScopeId::ROOT)
    });
    dom.provide_root_context(items_signal);

    let mut renderer =
        Renderer::mount_with_streams(dom, io::sink(), stream, io::sink(), Options::default())?;
    let manager = renderer
        .dom
        .in_scope(ScopeId::ROOT, consume_context::<FocusManager>);

    let mut norm = Normalizer::default();
    let mut trace = Vec::new();
    let mut current_items = initial;

    let mut snap = |trace: &mut Vec<String>, label: &str, items: &[ItemSpec], order: &[&str]| {
        let active = norm.format(manager.focused_id());
        let handles = shared.handles.borrow();
        let flags = order
            .iter()
            .map(|&name| {
                let focused = items
                    .iter()
                    .find(|item| item.name == name)
                    .and_then(|item| handles.get(item.key))
                    .is_some_and(|handle| handle.is_focused);
                format!("{name}={}", usize::from(focused))
            })
            .collect::<Vec<_>>()
            .join(",");
        trace.push(format!("{label}:{active}[{flags}]"));
    };

    let step_next = |renderer: &mut Renderer<io::Sink>, manager: &FocusManager| -> io::Result<()> {
        if supported {
            renderer.input(Input::Key(Key::press(KeyCode::Tab)))?;
        } else {
            manager.focus_next();
        }
        renderer.render()
    };
    let step_prev = |renderer: &mut Renderer<io::Sink>, manager: &FocusManager| -> io::Result<()> {
        if supported {
            let mut key = Key::press(KeyCode::Tab);
            key.shift = true;
            renderer.input(Input::Key(key))?;
        } else {
            manager.focus_previous();
        }
        renderer.render()
    };
    let apply = |renderer: &mut Renderer<io::Sink>,
                 mut signal: Signal<Vec<ItemSpec>>,
                 current: &mut Vec<ItemSpec>,
                 next: Vec<ItemSpec>|
     -> io::Result<()> {
        *current = next.clone();
        signal.set(next);
        renderer.render()
    };
    let target_focus = |renderer: &mut Renderer<io::Sink>, key: &str, id: &str| -> io::Result<()> {
        let handle = shared.handles.borrow().get(key).cloned().unwrap();
        handle.focus(id);
        renderer.render()
    };

    let all = ["g1", "exp", "d1", "idle", "d2"];
    let gen0_raw = manager.focused_id().unwrap();
    snap(&mut trace, "init", &current_items, &all);

    for i in 1..=3 {
        step_next(&mut renderer, &manager)?;
        snap(&mut trace, &format!("t{i}"), &current_items, &all);
    }
    step_prev(&mut renderer, &manager)?;
    snap(&mut trace, "p1", &current_items, &all);

    for (label, from, target) in [
        ("f-exp", "d1", "exp"),
        ("f-gen0", "exp", gen0_raw.as_str()),
        ("f-miss", "g1", "missing"),
        ("f-idle", "g1", "idle"),
    ] {
        target_focus(&mut renderer, from, target)?;
        snap(&mut trace, label, &current_items, &all);
    }

    apply(
        &mut renderer,
        items_signal,
        &mut current_items,
        reversed_items(false, "exp", false, Some((None, true, true))),
    )?;
    snap(&mut trace, "reord", &current_items, &all);
    for i in 1..=3 {
        step_next(&mut renderer, &manager)?;
        snap(&mut trace, &format!("ro{i}"), &current_items, &all);
    }

    apply(
        &mut renderer,
        items_signal,
        &mut current_items,
        reversed_items(false, "exp", false, Some((None, false, true))),
    )?;
    snap(&mut trace, "deact-g1", &current_items, &all);
    apply(
        &mut renderer,
        items_signal,
        &mut current_items,
        reversed_items(true, "exp", false, Some((None, false, true))),
    )?;
    snap(&mut trace, "react-idle", &current_items, &all);
    for i in 1..=4 {
        step_next(&mut renderer, &manager)?;
        snap(&mut trace, &format!("ri{i}"), &current_items, &all);
    }

    apply(
        &mut renderer,
        items_signal,
        &mut current_items,
        reversed_items(true, "exp", false, Some((None, true, true))),
    )?;
    snap(&mut trace, "react-g1", &current_items, &all);
    step_prev(&mut renderer, &manager)?;
    snap(&mut trace, "rg-prev", &current_items, &all);

    apply(
        &mut renderer,
        items_signal,
        &mut current_items,
        reversed_items(true, "exp", false, Some((None, true, false))),
    )?;
    snap(&mut trace, "auto-off", &current_items, &all);
    for i in 1..=4 {
        step_next(&mut renderer, &manager)?;
        snap(&mut trace, &format!("ao{i}"), &current_items, &all);
    }

    apply(
        &mut renderer,
        items_signal,
        &mut current_items,
        reversed_items(true, "exp", false, Some((Some("alt"), true, true))),
    )?;
    snap(&mut trace, "id-alt", &current_items, &all);
    apply(
        &mut renderer,
        items_signal,
        &mut current_items,
        reversed_items(true, "exp", false, Some((None, true, true))),
    )?;
    snap(&mut trace, "id-gen0", &current_items, &all);

    let no_g1 = ["exp", "d1", "idle", "d2"];
    apply(
        &mut renderer,
        items_signal,
        &mut current_items,
        reversed_items(true, "exp", false, None),
    )?;
    snap(&mut trace, "rm-g1", &current_items, &no_g1);

    target_focus(&mut renderer, "d1", "exp")?;
    snap(&mut trace, "pre-rep", &current_items, &no_g1);
    apply(
        &mut renderer,
        items_signal,
        &mut current_items,
        reversed_items(true, "exp2", false, None),
    )?;
    snap(&mut trace, "rep-noauto", &current_items, &no_g1);
    for i in 1..=3 {
        step_next(&mut renderer, &manager)?;
        snap(&mut trace, &format!("rn{i}"), &current_items, &no_g1);
    }

    apply(
        &mut renderer,
        items_signal,
        &mut current_items,
        reversed_items(true, "exp3", true, None),
    )?;
    snap(&mut trace, "rep-auto", &current_items, &no_g1);

    apply(
        &mut renderer,
        items_signal,
        &mut current_items,
        vec![ItemSpec::new("exp3", "exp", Some("exp"), false, false)],
    )?;
    snap(&mut trace, "all-off", &current_items, &["exp"]);
    trace.push(format!("raw0:{}", raw.borrow().join(",")));

    apply(
        &mut renderer,
        items_signal,
        &mut current_items,
        vec![ItemSpec::new("s1", "sole", None, true, true)],
    )?;
    snap(&mut trace, "sole1", &current_items, &["sole"]);
    trace.push(format!("raw1:{}", raw.borrow().join(",")));

    apply(
        &mut renderer,
        items_signal,
        &mut current_items,
        vec![ItemSpec::new("s2", "sole", None, true, true)],
    )?;
    snap(&mut trace, "sole2", &current_items, &["sole"]);
    trace.push(format!("raw2:{}", raw.borrow().join(",")));

    renderer.unmount()?;
    trace.push(format!("raw-end:{}", raw.borrow().join(",")));
    Ok(trace.join("|"))
}

#[component]
fn ChildNode(auto_focus: bool) -> Element {
    let shared = use_context::<Shared>();
    let result = use_focus(FocusOptions::default().id("c").auto_focus(auto_focus));
    shared.handles.borrow_mut().insert("c", result);
    let cleanup = shared.handles.clone();
    use_drop(move || {
        cleanup.borrow_mut().remove("c");
    });
    rsx! {}
}

fn parent_child_app() -> Element {
    let state = use_context::<Signal<(bool, bool)>>();
    let shared = use_context::<Shared>();
    let _manager = use_focus_manager();
    let parent = use_focus(FocusOptions::default().id("p").auto_focus(true));
    shared.handles.borrow_mut().insert("p", parent);
    let (show, child_auto) = state();
    rsx! {
        if show {
            ChildNode { auto_focus: child_auto }
        }
    }
}

fn run_parent_child() -> io::Result<String> {
    let raw = Rc::new(RefCell::new(Vec::<String>::new()));
    let log = raw.clone();
    let stream = InputStream::with_raw_mode(io::empty(), move |enabled| {
        log.borrow_mut()
            .push(if enabled { "on" } else { "off" }.into());
        Ok(())
    });

    let shared = Shared::default();
    let dom = VirtualDom::new(parent_child_app);
    dom.provide_root_context(shared.clone());
    let mut state = dom.in_scope(ScopeId::ROOT, || {
        Signal::new_in_scope((true, true), ScopeId::ROOT)
    });
    dom.provide_root_context(state);

    let mut renderer =
        Renderer::mount_with_streams(dom, io::sink(), stream, io::sink(), Options::default())?;
    let manager = renderer
        .dom
        .in_scope(ScopeId::ROOT, consume_context::<FocusManager>);

    let mut trace = Vec::new();
    let mut snap = |label: &str| {
        let active = manager.focused_id().unwrap_or_else(|| "-".into());
        let handles = shared.handles.borrow();
        let p = usize::from(handles.get("p").is_some_and(|h| h.is_focused));
        let c = usize::from(handles.get("c").is_some_and(|h| h.is_focused));
        trace.push(format!("{label}:{active}[p={p},c={c}]"));
    };

    snap("init");
    for label in ["t1", "t2"] {
        renderer.input(Input::Key(Key::press(KeyCode::Tab)))?;
        renderer.render()?;
        snap(label);
    }

    state.set((false, false));
    renderer.render()?;
    snap("hide");

    state.set((true, false));
    renderer.render()?;
    snap("remount");

    for label in ["rt1", "rt2"] {
        renderer.input(Input::Key(Key::press(KeyCode::Tab)))?;
        renderer.render()?;
        snap(label);
    }

    renderer.unmount()?;
    trace.push(format!("raw:{}", raw.borrow().join(",")));
    Ok(trace.join("|"))
}

pub(super) fn run() -> io::Result<()> {
    let snapshots = [run_main(true)?, run_main(false)?, run_parent_child()?];
    io::stdout().write_all(snapshots.join("\0").as_bytes())
}

// [spec:dtui:req:ink.input.focus/test]
#[test]
fn focus_identity_tracks_ids_order_and_raw_mode() -> Result<(), String> {
    struct FocusTrace {
        supported: bool,
        raw: Vec<String>,
        checkpoints: Vec<String>,
        nested: String,
    }

    fn collect(supported: bool) -> FocusTrace {
        let output = run_main(supported).unwrap();
        let (raw, checkpoints): (Vec<_>, Vec<_>) = output
            .split('|')
            .map(str::to_owned)
            .partition(|part| part.starts_with("raw"));
        FocusTrace {
            supported,
            raw,
            checkpoints,
            nested: run_parent_child().unwrap(),
        }
    }

    fn check(
        FocusTrace {
            supported,
            raw,
            checkpoints,
            nested,
        }: FocusTrace,
    ) -> Result<(), String> {
        let expected_raw: &[&str] = if supported {
            &[
                "raw0:on,off",
                "raw1:on,off,on",
                "raw2:on,off,on",
                "raw-end:on,off,on,off",
            ]
        } else {
            &["raw0:", "raw1:", "raw2:", "raw-end:"]
        };
        if raw != expected_raw {
            return Err(format!(
                "raw transitions for supported={supported}: {raw:?}"
            ));
        }
        for expected in [
            "init:gen0[g1=1,exp=0,d1=0,idle=0,d2=0]",
            "t2:dup[g1=0,exp=0,d1=1,idle=0,d2=1]",
            "f-gen0:gen0[g1=1,exp=0,d1=0,idle=0,d2=0]",
            "react-idle:-[g1=0,exp=0,d1=0,idle=0,d2=0]",
            "auto-off:-[g1=0,exp=0,d1=0,idle=0,d2=0]",
            "id-alt:alt[g1=1,exp=0,d1=0,idle=0,d2=0]",
            "id-gen0:gen0[g1=1,exp=0,d1=0,idle=0,d2=0]",
            "rm-g1:-[exp=0,d1=0,idle=0,d2=0]",
            "rep-noauto:-[exp=0,d1=0,idle=0,d2=0]",
            "rep-auto:exp[exp=1,d1=0,idle=0,d2=0]",
            "sole1:gen1[sole=1]",
            "sole2:gen2[sole=1]",
        ] {
            if !checkpoints.iter().any(|entry| entry == expected) {
                return Err(format!("missing checkpoint {expected} in {checkpoints:?}"));
            }
        }
        let expected_nested = "init:c[p=0,c=1]|t1:p[p=1,c=0]|t2:c[p=0,c=1]|hide:-[p=0,c=0]|remount:-[p=0,c=0]|rt1:p[p=1,c=0]|rt2:c[p=0,c=1]|raw:on,off";
        if nested != expected_nested {
            return Err(format!(
                "unexpected parent-child focus trace:\n  actual:   {nested}\n  expected: {expected_nested}"
            ));
        }
        Ok(())
    }

    let tty = collect(true);
    let pipe = collect(false);
    if tty.checkpoints != pipe.checkpoints {
        return Err(format!(
            "focus traces diverged between supported and unsupported streams:\n  tty:  {:?}\n  pipe: {:?}",
            tty.checkpoints, pipe.checkpoints
        ));
    }
    check(tty)?;
    check(pipe)
}
