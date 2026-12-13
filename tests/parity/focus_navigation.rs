use dioxus_tui::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, VecDeque},
    io::{self, Read, Write},
    rc::Rc,
    time::Duration,
};

#[derive(Clone, Default)]
struct BytePipe(Rc<RefCell<VecDeque<u8>>>);

impl BytePipe {
    fn write_str(&self, text: &str) {
        self.0.borrow_mut().extend(text.as_bytes());
    }
}

impl Read for BytePipe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut bytes = self.0.borrow_mut();
        if bytes.is_empty() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        bytes.read(buf)
    }
}

#[derive(Clone, Copy, PartialEq)]
struct TargetSpec {
    id: &'static str,
    active: bool,
    auto_focus: bool,
}

impl TargetSpec {
    const fn new(id: &'static str, active: bool, auto_focus: bool) -> Self {
        Self {
            id,
            active,
            auto_focus,
        }
    }
}

#[derive(Clone, Default)]
struct Shared {
    focused: Rc<RefCell<BTreeMap<&'static str, bool>>>,
    seen_keys: Rc<Cell<usize>>,
}

#[component]
fn Target(id: &'static str, active: bool, auto_focus: bool) -> Element {
    let shared = use_context::<Shared>();
    let handle = use_focus(
        FocusOptions::default()
            .id(id)
            .active(active)
            .auto_focus(auto_focus),
    );
    shared.focused.borrow_mut().insert(id, handle.is_focused);
    rsx! {}
}

fn scene_app() -> Element {
    let targets = use_context::<Vec<TargetSpec>>();
    let shared = use_context::<Shared>();
    let _manager = use_focus_manager();
    let seen = shared.seen_keys.clone();
    use_input(true, move |_key| {
        seen.set(seen.get() + 1);
    });
    rsx! {
        for target in targets {
            Target {
                key: "{target.id}",
                id: target.id,
                active: target.active,
                auto_focus: target.auto_focus,
            }
        }
    }
}

struct Session {
    renderer: Renderer<io::Sink>,
    manager: FocusManager,
    pipe: BytePipe,
    clock: Rc<Cell<Duration>>,
    now_ms: u64,
    shared: Shared,
    names: Vec<&'static str>,
    trace: Vec<String>,
}

impl Session {
    fn start(targets: Vec<TargetSpec>) -> io::Result<Self> {
        let pipe = BytePipe::default();
        let clock = Rc::new(Cell::new(Duration::ZERO));
        let now = clock.clone();
        let shared = Shared::default();
        let names = targets.iter().map(|t| t.id).collect();
        let dom = VirtualDom::new(scene_app);
        dom.provide_root_context(targets);
        dom.provide_root_context(shared.clone());
        let options = dioxus_tui::runtime::FrameOptions::from(Options {
            exit_on_ctrl_c: false,
            ..Default::default()
        })
        .with_clock(move || now.get());
        let renderer = Renderer::mount_with_streams(
            dom,
            io::sink(),
            InputStream::with_raw_mode(pipe.clone(), |_| Ok(())),
            io::sink(),
            options,
        )?;
        let manager = renderer
            .dom
            .in_scope(ScopeId::ROOT, consume_context::<FocusManager>);
        Ok(Self {
            renderer,
            manager,
            pipe,
            clock,
            now_ms: 0,
            shared,
            names,
            trace: Vec::new(),
        })
    }

    fn snap(&mut self, label: &str) {
        let active = self.manager.focused_id().unwrap_or_else(|| "-".into());
        let focused = self.shared.focused.borrow();
        let flags = self
            .names
            .iter()
            .map(|&name| {
                format!(
                    "{name}={}",
                    usize::from(focused.get(name).copied().unwrap_or(false))
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let keys = self.shared.seen_keys.get();
        self.trace.push(format!("{label}:{active}[{flags}]#{keys}"));
    }

    fn send(&mut self, chunk: &str) -> io::Result<()> {
        self.pipe.write_str(chunk);
        self.renderer.read_input()?;
        self.renderer.render()
    }

    fn send_flushed(&mut self, chunk: &str) -> io::Result<()> {
        self.pipe.write_str(chunk);
        self.renderer.read_input()?;
        self.now_ms += 20;
        let time = Duration::from_millis(self.now_ms);
        self.clock.set(time);
        self.renderer.tick(time)?;
        self.renderer.render()
    }

    fn call(&mut self, op: impl FnOnce(&FocusManager)) -> io::Result<()> {
        op(&self.manager);
        self.renderer.render()
    }

    fn finish(self) -> io::Result<String> {
        self.renderer.unmount()?;
        Ok(self.trace.join("|"))
    }
}

fn run_disabled_and_wrap() -> io::Result<String> {
    let mut s = Session::start(vec![
        TargetSpec::new("a", true, false),
        TargetSpec::new("b", false, false),
        TargetSpec::new("c", true, false),
        TargetSpec::new("d", false, false),
        TargetSpec::new("e", true, false),
    ])?;

    s.snap("init");
    s.call(FocusManager::focus_next)?;
    s.snap("next0");
    s.call(FocusManager::focus_previous)?;
    s.snap("prev-wrap");
    s.call(FocusManager::focus_previous)?;
    s.snap("prev1");
    s.call(FocusManager::focus_previous)?;
    s.snap("prev2");
    s.call(FocusManager::focus_next)?;
    s.snap("next1");
    s.call(FocusManager::focus_next)?;
    s.snap("next2");
    s.call(FocusManager::focus_next)?;
    s.snap("next-wrap");
    s.send("\x1b[27u")?;
    s.snap("esc-clear");
    s.call(FocusManager::focus_previous)?;
    s.snap("prev0");

    s.call(|m| {
        assert!(m.focus("c"));
    })?;
    s.snap("focus-c");
    s.call(|m| {
        assert!(!m.focus("missing"));
    })?;
    s.snap("focus-missing");
    s.call(|m| {
        assert!(!m.focus("b"));
    })?;
    s.snap("focus-inactive-b");
    s.call(|m| {
        assert!(!m.focus("d"));
    })?;
    s.snap("focus-inactive-d");
    s.call(|m| {
        assert!(m.focus("e"));
    })?;
    s.snap("focus-e");

    s.call(FocusManager::disable_focus)?;
    s.snap("disable");
    s.send("\t")?;
    s.snap("dis-tab");
    s.send("\x1b[Z")?;
    s.snap("dis-btab");
    s.call(FocusManager::focus_next)?;
    s.snap("dis-next1");
    s.call(FocusManager::focus_next)?;
    s.snap("dis-next2");
    s.call(FocusManager::focus_previous)?;
    s.snap("dis-prev1");
    s.call(FocusManager::focus_previous)?;
    s.snap("dis-prev-wrap");
    s.call(|m| {
        assert!(!m.focus("missing"));
    })?;
    s.snap("dis-focus-miss");
    s.call(|m| {
        assert!(!m.focus("b"));
    })?;
    s.snap("dis-focus-off");
    s.call(|m| {
        assert!(m.focus("c"));
    })?;
    s.snap("dis-focus-c");
    s.send("\t")?;
    s.snap("dis-tab-active");
    s.send("\x1b[Z")?;
    s.snap("dis-btab-active");
    s.send("\x1b[9u")?;
    s.snap("dis-ktab-active");
    s.send_flushed("\x1b")?;
    s.snap("dis-esc-legacy");
    s.send("\x1b[27u")?;
    s.snap("dis-esc-kitty");
    s.call(FocusManager::disable_focus)?;
    s.snap("disable-again");
    s.call(|m| {
        assert!(m.focus("a"));
    })?;
    s.snap("dis-focus-a");

    s.call(FocusManager::enable_focus)?;
    s.snap("enable");
    s.send("\t")?;
    s.snap("en-tab");
    s.send("\x1b[27u")?;
    s.snap("en-esc");

    s.finish()
}

fn run_tab_and_escape_keys() -> io::Result<String> {
    let mut s = Session::start(vec![
        TargetSpec::new("a", true, true),
        TargetSpec::new("b", false, false),
        TargetSpec::new("c", true, false),
        TargetSpec::new("d", false, false),
        TargetSpec::new("e", true, false),
    ])?;

    s.snap("init");
    for (label, seq) in [
        ("tab", "\t"),
        ("btab", "\x1b[Z"),
        ("ktab-press", "\x1b[9u"),
        ("ktab-press1", "\x1b[9;1:1u"),
        ("ktab-repeat", "\x1b[9;1:2u"),
        ("ktab-release", "\x1b[9;1:3u"),
        ("kstab-press", "\x1b[9;2u"),
        ("kstab-repeat", "\x1b[9;2:2u"),
        ("kstab-release", "\x1b[9;2:3u"),
        ("meta-tab", "\x1b\t"),
        ("meta-btab", "\x1b\x1b[Z"),
        ("csi-ctrl-btab", "\x1b[1;5Z"),
        ("csi-alt-btab", "\x1b[1;3Z"),
        ("k-alt-tab", "\x1b[9;3u"),
        ("k-ctrl-tab", "\x1b[9;5u"),
        ("k-ctrl-stab", "\x1b[9;6u"),
        ("k-super-tab", "\x1b[9;9u"),
        ("k-hyper-tab", "\x1b[9;17u"),
        ("k-meta-tab", "\x1b[9;33u"),
        ("k-caps-tab", "\x1b[9;65u"),
        ("k-num-stab", "\x1b[9;130u"),
    ] {
        s.send(seq)?;
        s.snap(label);
    }

    s.send_flushed("\x1b\x1b")?;
    s.snap("meta-esc");
    for (label, seq) in [
        ("k-shift-esc", "\x1b[27;2u"),
        ("k-alt-esc", "\x1b[27;3u"),
        ("k-ctrl-esc", "\x1b[27;5u"),
        ("k-super-esc", "\x1b[27;9u"),
        ("k-hyper-esc", "\x1b[27;17u"),
        ("k-meta-esc", "\x1b[27;33u"),
        ("k-esc-release", "\x1b[27;1:3u"),
    ] {
        s.send(seq)?;
        s.snap(label);
    }

    s.send_flushed("\x1b")?;
    s.snap("esc-legacy");

    s.call(|m| {
        assert!(m.focus("c"));
    })?;
    s.snap("refocus-c");
    s.send("\x1b[27;1:1u")?;
    s.snap("k-esc-press");

    s.call(|m| {
        assert!(m.focus("e"));
    })?;
    s.snap("refocus-e");
    s.send("\x1b[27;1:2u")?;
    s.snap("k-esc-repeat");

    s.call(|m| {
        assert!(m.focus("a"));
    })?;
    s.snap("refocus-a");
    s.send("\x1b[27;65u")?;
    s.snap("k-caps-esc");

    s.call(|m| {
        assert!(m.focus("c"));
    })?;
    s.snap("refocus-c2");
    s.send("\x1b[27;129u")?;
    s.snap("k-num-esc");

    s.finish()
}

fn run_edge_registries() -> io::Result<String> {
    let all_inactive = {
        let mut s = Session::start(vec![
            TargetSpec::new("b", false, false),
            TargetSpec::new("d", false, false),
        ])?;
        s.snap("init");
        s.call(FocusManager::focus_next)?;
        s.snap("next");
        s.call(FocusManager::focus_previous)?;
        s.snap("prev");
        s.call(|m| {
            assert!(!m.focus("b"));
        })?;
        s.snap("focus-b");
        s.call(|m| {
            assert!(!m.focus("missing"));
        })?;
        s.snap("focus-miss");
        s.send("\t")?;
        s.snap("tab");
        s.send("\x1b[Z")?;
        s.snap("btab");
        s.send("\x1b[27u")?;
        s.snap("esc");
        s.finish()?
    };

    let single_active = {
        let mut s = Session::start(vec![
            TargetSpec::new("only", true, false),
            TargetSpec::new("off", false, false),
        ])?;
        s.snap("init");
        s.call(FocusManager::focus_previous)?;
        s.snap("prev");
        s.call(FocusManager::focus_next)?;
        s.snap("next");
        s.call(FocusManager::focus_previous)?;
        s.snap("prev2");
        s.call(FocusManager::disable_focus)?;
        s.snap("disable");
        s.call(FocusManager::focus_next)?;
        s.snap("dis-next");
        s.call(FocusManager::enable_focus)?;
        s.snap("enable");
        s.send("\x1b[27u")?;
        s.snap("esc");
        s.finish()?
    };

    Ok(format!("{all_inactive}\n{single_active}"))
}

fn replay() -> io::Result<String> {
    let sections = [
        run_disabled_and_wrap()?,
        run_tab_and_escape_keys()?,
        run_edge_registries()?,
    ];
    Ok(sections.join("\0"))
}

pub(super) fn run() -> io::Result<()> {
    io::stdout().write_all(replay()?.as_bytes())
}

// [spec:dtui:req:ink.input.navigation/test]
#[test]
fn focus_navigation_matches_disabled_wrap_and_key_rules() -> Result<(), String> {
    struct NavigationReport {
        disabled_and_wrap: BTreeMap<String, String>,
        tab_and_escape: BTreeMap<String, String>,
        all_inactive: String,
        single_active: String,
    }

    fn index_section(section: &str) -> BTreeMap<String, String> {
        section
            .split('|')
            .filter_map(|entry| entry.split_once(':'))
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect()
    }

    fn collect_navigation() -> NavigationReport {
        let output = replay().unwrap();
        let mut sections = output.split('\0');
        let disabled_and_wrap = index_section(sections.next().unwrap());
        let tab_and_escape = index_section(sections.next().unwrap());
        let (all_inactive, single_active) = sections.next().unwrap().split_once('\n').unwrap();
        NavigationReport {
            disabled_and_wrap,
            tab_and_escape,
            all_inactive: all_inactive.to_owned(),
            single_active: single_active.to_owned(),
        }
    }

    fn assert_entries(
        section: &str,
        actual: &BTreeMap<String, String>,
        expected: &[(&str, &str)],
    ) -> Result<(), String> {
        for &(label, want) in expected {
            match actual.get(label).map(String::as_str) {
                Some(got) if got == want => {}
                got => return Err(format!("{section}.{label}: got {got:?}, want {want:?}")),
            }
        }
        Ok(())
    }

    fn check_navigation(
        NavigationReport {
            disabled_and_wrap,
            tab_and_escape,
            all_inactive,
            single_active,
        }: NavigationReport,
    ) -> Result<(), String> {
        assert_entries(
            "disabled_and_wrap",
            &disabled_and_wrap,
            &[
                ("init", "-[a=0,b=0,c=0,d=0,e=0]#0"),
                ("next0", "a[a=1,b=0,c=0,d=0,e=0]#0"),
                ("prev-wrap", "e[a=0,b=0,c=0,d=0,e=1]#0"),
                ("next-wrap", "a[a=1,b=0,c=0,d=0,e=0]#0"),
                ("esc-clear", "-[a=0,b=0,c=0,d=0,e=0]#1"),
                ("prev0", "e[a=0,b=0,c=0,d=0,e=1]#1"),
                ("focus-missing", "c[a=0,b=0,c=1,d=0,e=0]#1"),
                ("focus-inactive-b", "c[a=0,b=0,c=1,d=0,e=0]#1"),
                ("disable", "-[a=0,b=0,c=0,d=0,e=0]#1"),
                ("dis-tab", "-[a=0,b=0,c=0,d=0,e=0]#2"),
                ("dis-btab", "-[a=0,b=0,c=0,d=0,e=0]#3"),
                ("dis-next1", "a[a=1,b=0,c=0,d=0,e=0]#3"),
                ("dis-prev-wrap", "e[a=0,b=0,c=0,d=0,e=1]#3"),
                ("dis-focus-c", "c[a=0,b=0,c=1,d=0,e=0]#3"),
                ("dis-tab-active", "c[a=0,b=0,c=1,d=0,e=0]#4"),
                ("dis-esc-legacy", "c[a=0,b=0,c=1,d=0,e=0]#7"),
                ("dis-esc-kitty", "c[a=0,b=0,c=1,d=0,e=0]#8"),
                ("disable-again", "-[a=0,b=0,c=0,d=0,e=0]#8"),
                ("dis-focus-a", "a[a=1,b=0,c=0,d=0,e=0]#8"),
                ("enable", "a[a=1,b=0,c=0,d=0,e=0]#8"),
                ("en-tab", "c[a=0,b=0,c=1,d=0,e=0]#9"),
                ("en-esc", "-[a=0,b=0,c=0,d=0,e=0]#10"),
            ],
        )?;

        assert_entries(
            "tab_and_escape",
            &tab_and_escape,
            &[
                ("init", "a[a=1,b=0,c=0,d=0,e=0]#0"),
                ("ktab-repeat", "a[a=1,b=0,c=0,d=0,e=0]#5"),
                ("ktab-release", "a[a=1,b=0,c=0,d=0,e=0]#6"),
                ("kstab-press", "e[a=0,b=0,c=0,d=0,e=1]#7"),
                ("kstab-release", "c[a=0,b=0,c=1,d=0,e=0]#9"),
                ("meta-tab", "c[a=0,b=0,c=1,d=0,e=0]#10"),
                ("k-ctrl-tab", "c[a=0,b=0,c=1,d=0,e=0]#15"),
                ("k-super-tab", "c[a=0,b=0,c=1,d=0,e=0]#17"),
                ("k-hyper-tab", "c[a=0,b=0,c=1,d=0,e=0]#18"),
                ("k-meta-tab", "c[a=0,b=0,c=1,d=0,e=0]#19"),
                ("k-caps-tab", "e[a=0,b=0,c=0,d=0,e=1]#20"),
                ("k-num-stab", "c[a=0,b=0,c=1,d=0,e=0]#21"),
                ("meta-esc", "c[a=0,b=0,c=1,d=0,e=0]#22"),
                ("k-shift-esc", "c[a=0,b=0,c=1,d=0,e=0]#23"),
                ("k-esc-release", "c[a=0,b=0,c=1,d=0,e=0]#29"),
                ("esc-legacy", "-[a=0,b=0,c=0,d=0,e=0]#30"),
                ("k-esc-press", "-[a=0,b=0,c=0,d=0,e=0]#31"),
                ("k-esc-repeat", "-[a=0,b=0,c=0,d=0,e=0]#32"),
                ("k-caps-esc", "-[a=0,b=0,c=0,d=0,e=0]#33"),
                ("k-num-esc", "-[a=0,b=0,c=0,d=0,e=0]#34"),
            ],
        )?;

        let expected_inactive = "init:-[b=0,d=0]#0|next:-[b=0,d=0]#0|prev:-[b=0,d=0]#0|focus-b:-[b=0,d=0]#0|focus-miss:-[b=0,d=0]#0|tab:-[b=0,d=0]#1|btab:-[b=0,d=0]#2|esc:-[b=0,d=0]#3";
        if all_inactive != expected_inactive {
            return Err(format!("all_inactive mismatch: {all_inactive}"));
        }
        let expected_single = "init:-[only=0,off=0]#0|prev:only[only=1,off=0]#0|next:only[only=1,off=0]#0|prev2:only[only=1,off=0]#0|disable:-[only=0,off=0]#0|dis-next:only[only=1,off=0]#0|enable:only[only=1,off=0]#0|esc:-[only=0,off=0]#1";
        if single_active != expected_single {
            return Err(format!("single_active mismatch: {single_active}"));
        }
        Ok(())
    }

    check_navigation(collect_navigation())
}
