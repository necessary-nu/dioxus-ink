use super::{Key, Mouse, use_focus_manager};
use crate::runtime::use_stdin;
use dioxus_core::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

// [spec:dtui:req:ink.input.listeners]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputOptions {
    pub active: bool,
}

impl Default for InputOptions {
    fn default() -> Self {
        Self { active: true }
    }
}

impl InputOptions {
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }
}

impl From<bool> for InputOptions {
    fn from(active: bool) -> Self {
        Self { active }
    }
}

#[derive(Clone)]
pub(super) enum Target {
    Key(Callback<Key>),
    Paste(Callback<String>),
    Mouse(Callback<Mouse>),
}

struct Entry {
    token: usize,
    scope: ScopeId,
    target: Target,
    // Marks subscriptions added during the current commit so nested mounts and
    // simultaneous reactivations order children before ancestors while keeping
    // earlier-commit subscriptions ahead of them.
    fresh: bool,
}

pub(super) struct Registry {
    next_token: Cell<usize>,
    entries: RefCell<Vec<Entry>>,
}

impl Registry {
    pub(super) fn new() -> Self {
        Self {
            next_token: Cell::new(0),
            entries: RefCell::default(),
        }
    }

    pub(super) fn next_token(&self) -> usize {
        let token = self.next_token.get();
        self.next_token.set(token + 1);
        token
    }

    fn insert_position(entries: &[Entry], scope: ScopeId) -> usize {
        let runtime = dioxus_vdom::Runtime::current();
        let ancestors = std::iter::successors(runtime.parent_scope(scope), |&parent| {
            runtime.parent_scope(parent)
        });
        ancestors
            .filter_map(|ancestor| {
                entries
                    .iter()
                    .position(|entry| entry.fresh && entry.scope == ancestor)
            })
            .min()
            .unwrap_or(entries.len())
    }

    pub(super) fn sync(&self, token: usize, scope: ScopeId, active: bool, target: Target) {
        let mut entries = self.entries.borrow_mut();
        if !active {
            entries.retain(|entry| entry.token != token);
            return;
        }
        if let Some(slot) = entries.iter_mut().find(|entry| entry.token == token) {
            slot.target = target;
            return;
        }
        let index = Self::insert_position(&entries, scope);
        entries.insert(
            index,
            Entry {
                token,
                scope,
                target,
                fresh: true,
            },
        );
    }

    pub(super) fn remove(&self, token: usize) {
        self.entries
            .borrow_mut()
            .retain(|entry| entry.token != token);
    }

    pub(super) fn snapshot(&self) -> Vec<Target> {
        self.entries
            .borrow()
            .iter()
            .map(|entry| entry.target.clone())
            .collect()
    }

    pub(super) fn has_any(&self) -> bool {
        !self.entries.borrow().is_empty()
    }

    pub(super) fn has_paste(&self) -> bool {
        self.entries
            .borrow()
            .iter()
            .any(|entry| matches!(entry.target, Target::Paste(_)))
    }

    pub(super) fn has_mouse(&self) -> bool {
        self.entries
            .borrow()
            .iter()
            .any(|entry| matches!(entry.target, Target::Mouse(_)))
    }

    pub(super) fn finish_commit(&self) {
        for entry in self.entries.borrow_mut().iter_mut() {
            entry.fresh = false;
        }
    }
}

struct HookState {
    token: usize,
    raw_requested: bool,
}

fn use_listener(options: InputOptions, target: Target) {
    let manager = use_focus_manager();
    if manager.is_headless() {
        return;
    }
    let stdin = use_stdin();
    let state = use_hook(|| {
        Rc::new(RefCell::new(HookState {
            token: manager.0.listeners.next_token(),
            raw_requested: false,
        }))
    });

    let cleanup = manager.clone();
    let token = state.borrow().token;
    use_drop(move || {
        cleanup.0.listeners.remove(token);
    });

    let scope = dioxus_vdom::current_scope_id();
    manager
        .0
        .listeners
        .sync(token, scope, options.active, target);

    let mut hook = state.borrow_mut();
    let want_raw = options.active && stdin.is_raw_mode_supported();
    if want_raw && !hook.raw_requested {
        if stdin.set_raw_mode(true).is_ok() {
            hook.raw_requested = true;
        }
    } else if !want_raw && hook.raw_requested {
        let _ = stdin.set_raw_mode(false);
        hook.raw_requested = false;
    }
}

// [spec:dtui:req:ink.input.paste]
pub fn use_paste(options: impl Into<InputOptions>, mut handler: impl FnMut(String) + 'static) {
    let callback = use_callback(move |text| crate::runtime::discrete_updates(|| handler(text)));
    use_listener(options.into(), Target::Paste(callback));
}

/// Subscribe to terminal mouse events (enables SGR 1006 mouse capture while active).
pub fn use_mouse(options: impl Into<InputOptions>, mut handler: impl FnMut(Mouse) + 'static) {
    let callback = use_callback(move |mouse| crate::runtime::discrete_updates(|| handler(mouse)));
    use_listener(options.into(), Target::Mouse(callback));
}

// [spec:dtui:req:ink.input.keys]
// [spec:dtui:req:ink.input.listeners]
// [spec:dtui:req:ink.input.priority]
pub fn use_input(options: impl Into<InputOptions>, mut handler: impl FnMut(Key) + 'static) {
    let callback = use_callback(move |key| crate::runtime::discrete_updates(|| handler(key)));
    use_listener(options.into(), Target::Key(callback));
}

// [spec:dtui:req:ink.input.keys]
// [spec:dtui:req:ink.input.listeners]
pub fn use_input_with_text(
    options: impl Into<InputOptions>,
    mut handler: impl FnMut(&str, Key) + 'static,
) {
    use_input(options, move |key| {
        let text = key.input.clone();
        handler(&text, key);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        input::{Input, KeyCode},
        output::Options,
        runtime::{InputStream, Renderer},
    };
    use std::io;

    #[derive(Clone, Default)]
    struct Log(Rc<RefCell<Vec<String>>>);

    impl Log {
        fn push(&self, entry: impl Into<String>) {
            self.0.borrow_mut().push(entry.into());
        }

        fn take(&self) -> Vec<String> {
            self.0.take()
        }
    }

    #[derive(Clone, PartialEq)]
    struct Config {
        parent_active: bool,
        child_active: bool,
        show_child: bool,
        version: u8,
    }

    #[component]
    fn Child(active: bool, version: u8) -> Element {
        let log = use_context::<Log>();
        use_input_with_text(active, move |text, _| {
            log.push(format!("child@{version}:{text}"));
        });
        rsx! {}
    }

    fn nested_app() -> Element {
        let config = use_context::<Signal<Config>>();
        let log = use_context::<Log>();
        let state = config();
        let parent_log = log.clone();
        use_input_with_text(
            InputOptions::default().active(state.parent_active),
            move |text, _| {
                parent_log.push(format!("parent@{}:{text}", state.version));
            },
        );
        rsx! {
            if state.show_child {
                Child { active: state.child_active, version: state.version }
            }
        }
    }

    impl Config {
        const fn new(
            parent_active: bool,
            child_active: bool,
            show_child: bool,
            version: u8,
        ) -> Self {
            Self {
                parent_active,
                child_active,
                show_child,
                version,
            }
        }
    }

    fn mount_nested(
        initial: Config,
        stream: InputStream,
    ) -> (Renderer<io::Sink>, Signal<Config>, Log) {
        let log = Log::default();
        let dom = VirtualDom::new(nested_app);
        dom.provide_root_context(log.clone());
        let config = dom.in_scope(ScopeId::ROOT, || {
            Signal::new_in_scope(initial, ScopeId::ROOT)
        });
        dom.provide_root_context(config);
        let renderer =
            Renderer::mount_with_streams(dom, io::sink(), stream, io::sink(), Options::default())
                .unwrap();
        (renderer, config, log)
    }

    // [spec:dtui:req:ink.input.listeners/test]
    #[test]
    fn toggles_replace_callbacks_and_balance_raw_mode() -> Result<(), String> {
        struct Observed {
            supported: bool,
            default_active: bool,
            dispatches: Vec<Vec<String>>,
            raw: Vec<bool>,
        }

        fn exercise(supported: bool) -> Observed {
            let raw = Rc::new(RefCell::new(Vec::new()));
            let stream = if supported {
                let transitions = raw.clone();
                InputStream::with_raw_mode(io::empty(), move |enabled| {
                    transitions.borrow_mut().push(enabled);
                    Ok(())
                })
            } else {
                InputStream::from(io::empty())
            };
            let (mut renderer, mut config, log) =
                mount_nested(Config::new(false, false, true, 1), stream);
            let steps = [
                (None, 'a'),
                (Some(Config::new(true, true, true, 1)), 'b'),
                (Some(Config::new(true, true, true, 2)), 'c'),
                (Some(Config::new(true, false, true, 2)), 'd'),
                (Some(Config::new(true, true, true, 2)), 'e'),
                (Some(Config::new(false, true, false, 2)), 'f'),
            ];
            let mut dispatches = Vec::new();
            for (next, ch) in steps {
                if let Some(next) = next {
                    config.set(next);
                    renderer.render().unwrap();
                }
                renderer
                    .input(Input::Key(Key::press(KeyCode::Char(ch))))
                    .unwrap();
                dispatches.push(log.take());
            }
            renderer.unmount().unwrap();
            Observed {
                supported,
                default_active: InputOptions::default().active,
                dispatches,
                raw: raw.take(),
            }
        }

        fn verify(
            Observed {
                supported,
                default_active,
                dispatches,
                raw,
            }: Observed,
        ) -> Result<(), String> {
            if !default_active {
                return Err("InputOptions::default() should default to active".into());
            }
            let expected: Vec<Vec<&str>> = vec![
                vec![],
                vec!["child@1:b", "parent@1:b"],
                vec!["child@2:c", "parent@2:c"],
                vec!["parent@2:d"],
                vec!["parent@2:e", "child@2:e"],
                vec![],
            ];
            let actual: Vec<Vec<&str>> = dispatches
                .iter()
                .map(|step| step.iter().map(String::as_str).collect())
                .collect();
            if actual != expected {
                return Err(format!("dispatch trace {actual:?} != {expected:?}"));
            }
            let expected_raw: &[bool] = if supported { &[true, false] } else { &[] };
            if raw != expected_raw {
                return Err(format!("raw transitions {raw:?} != {expected_raw:?}"));
            }
            Ok(())
        }

        let tty = exercise(true);
        let pipe = exercise(false);
        verify(tty)?;
        verify(pipe)
    }

    #[test]
    fn denied_raw_mode_enable_recovers_on_retry() {
        let denied = Rc::new(Cell::new(true));
        let transitions = Rc::new(RefCell::new(Vec::new()));
        let denied_flag = denied.clone();
        let raw_log = transitions.clone();
        let stream = InputStream::with_raw_mode(io::empty(), move |enabled| {
            if enabled && denied_flag.replace(false) {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            raw_log.borrow_mut().push(enabled);
            Ok(())
        });
        let (mut renderer, mut config, _) =
            mount_nested(Config::new(true, false, false, 1), stream);
        assert!(transitions.borrow().is_empty());
        config.set(Config::new(true, false, false, 2));
        renderer.render().unwrap();
        assert_eq!(*transitions.borrow(), [true]);
        config.set(Config::new(false, false, false, 2));
        renderer.render().unwrap();
        assert_eq!(*transitions.borrow(), [true, false]);
        renderer.unmount().unwrap();
    }
}
