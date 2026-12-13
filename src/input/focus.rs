use super::{FocusManager, Key, KeyCode, use_focus_manager};
use crate::runtime::use_stdin;
use dioxus_core::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusOptions {
    pub id: Option<String>,
    pub active: bool,
    pub auto_focus: bool,
}

impl Default for FocusOptions {
    fn default() -> Self {
        Self {
            id: None,
            active: true,
            auto_focus: false,
        }
    }
}

impl FocusOptions {
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn auto_focus(mut self, auto_focus: bool) -> Self {
        self.auto_focus = auto_focus;
        self
    }
}

impl From<&str> for FocusOptions {
    fn from(id: &str) -> Self {
        Self::default().id(id)
    }
}

impl From<String> for FocusOptions {
    fn from(id: String) -> Self {
        Self::default().id(id)
    }
}

impl From<Option<&str>> for FocusOptions {
    fn from(id: Option<&str>) -> Self {
        Self {
            id: id.map(str::to_owned),
            ..Self::default()
        }
    }
}

impl From<Option<String>> for FocusOptions {
    fn from(id: Option<String>) -> Self {
        Self {
            id,
            ..Self::default()
        }
    }
}

#[derive(Clone)]
pub struct Focus {
    pub is_focused: bool,
    manager: FocusManager,
}

impl Focus {
    pub fn focus(&self, id: &str) -> bool {
        self.manager.focus(id)
    }
}

struct FocusEntry {
    token: usize,
    scope: ScopeId,
    id: String,
    active: bool,
    auto_focus: bool,
    // Fresh marks registrations created or re-registered during the current commit
    // so child-before-parent mount ordering and same-commit replacements stay distinct
    // from already-mounted entries.
    fresh: bool,
}

pub(super) struct Registry {
    next_token: Cell<usize>,
    next_id: Cell<usize>,
    auto_focused_token: Cell<Option<usize>>,
    entries: RefCell<Vec<FocusEntry>>,
    enabled: Cell<bool>,
    focused: Signal<Option<String>>,
}

impl Registry {
    pub(super) fn new() -> Self {
        Self {
            next_token: Cell::new(0),
            next_id: Cell::new(0),
            auto_focused_token: Cell::new(None),
            entries: RefCell::default(),
            enabled: Cell::new(true),
            focused: Signal::new_in_scope(None, ScopeId::ROOT),
        }
    }

    fn next_token(&self) -> usize {
        let token = self.next_token.get();
        self.next_token.set(token + 1);
        token
    }

    fn next_generated_id(&self) -> String {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        format!("_focus_{id}_")
    }

    pub(super) fn focused_id(&self) -> Option<String> {
        self.focused.read().clone()
    }

    fn set_focused(&self, id: Option<String>) {
        if self.focused.try_peek().is_ok_and(|current| *current == id) {
            return;
        }
        let mut signal = self.focused;
        if let Ok(mut current) = signal.try_write() {
            *current = id;
        }
    }

    pub(super) fn clear(&self) {
        self.auto_focused_token.set(None);
        self.set_focused(None);
    }

    fn active_ids(&self) -> Vec<String> {
        let mut seen = Vec::new();
        let mut active = Vec::new();
        for entry in self.entries.borrow().iter() {
            if seen.contains(&entry.id) {
                continue;
            }
            seen.push(entry.id.clone());
            if entry.active {
                active.push(entry.id.clone());
            }
        }
        active
    }

    // [spec:dtui:req:ink.input.navigation]
    pub(super) fn set_enabled(&self, enabled: bool) {
        self.enabled.set(enabled);
        if !enabled {
            self.clear();
        }
    }

    // [spec:dtui:req:ink.input.navigation]
    pub(super) fn focus(&self, id: &str) -> bool {
        if self
            .entries
            .borrow()
            .iter()
            .any(|entry| entry.id == id && entry.active)
        {
            self.auto_focused_token.set(None);
            self.set_focused(Some(id.into()));
            return true;
        }
        false
    }

    // [spec:dtui:req:ink.input.navigation]
    pub(super) fn traverse(&self, reverse: bool) {
        let mut ids = self.active_ids();
        if reverse {
            ids.reverse();
        }
        if ids.is_empty() {
            self.clear();
            return;
        }
        let index = ids
            .iter()
            .position(|id| self.focused.peek().as_ref() == Some(id))
            .map_or(0, |i| (i + 1) % ids.len());
        self.auto_focused_token.set(None);
        self.set_focused(Some(ids.swap_remove(index)));
    }

    // [spec:dtui:req:ink.input.navigation]
    pub(super) fn handle_key(&self, key: &Key) {
        if !self.enabled.get()
            || key.is_release()
            || key.ctrl
            || key.meta
            || key.super_key
            || key.hyper
        {
            return;
        }
        match key.code {
            KeyCode::Tab => self.traverse(key.shift),
            KeyCode::Escape if !key.shift => self.clear(),
            _ => {}
        }
    }

    fn insert_position(entries: &[FocusEntry], scope: ScopeId) -> usize {
        // Ink executes child effects before their ancestors within the same commit.
        // Entries from earlier commits stay ahead of newly mounted descendants.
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

    fn try_auto_focus(&self, token: usize, id: &str, index: usize) {
        if !self.enabled.get() {
            return;
        }
        let empty = self
            .focused
            .try_peek()
            .is_ok_and(|current| current.is_none());
        let earlier_than_winner = self.auto_focused_token.get().is_some_and(|winner| {
            self.entries
                .borrow()
                .iter()
                .position(|entry| entry.token == winner)
                .is_some_and(|winner_index| index < winner_index)
        });
        if empty || earlier_than_winner {
            self.auto_focused_token.set(Some(token));
            self.set_focused(Some(id.to_owned()));
        }
    }

    fn claim_pending_auto_focus(&self) {
        if !self.enabled.get() || self.focused.try_peek().is_ok_and(|cur| cur.is_some()) {
            return;
        }
        let candidate = self
            .entries
            .borrow()
            .iter()
            .find(|entry| entry.fresh && entry.auto_focus && entry.active)
            .map(|entry| (entry.token, entry.id.clone()));
        if let Some((token, id)) = candidate {
            self.auto_focused_token.set(Some(token));
            self.set_focused(Some(id));
        }
    }

    fn activate(&self, id: &str) {
        for entry in self.entries.borrow_mut().iter_mut() {
            if entry.id == id {
                entry.active = true;
            }
        }
    }

    fn deactivate(&self, id: &str) {
        for entry in self.entries.borrow_mut().iter_mut() {
            if entry.id == id {
                entry.active = false;
            }
        }
        if self
            .focused
            .try_peek()
            .is_ok_and(|current| current.as_deref() == Some(id))
        {
            self.auto_focused_token.set(None);
            self.set_focused(None);
        }
    }

    fn register(&self, token: usize, scope: ScopeId, id: String, active: bool, auto_focus: bool) {
        let index = {
            let mut entries = self.entries.borrow_mut();
            let index = Self::insert_position(&entries, scope);
            entries.insert(
                index,
                FocusEntry {
                    token,
                    scope,
                    id: id.clone(),
                    active: true,
                    auto_focus,
                    fresh: true,
                },
            );
            index
        };
        if active {
            self.activate(&id);
            if auto_focus {
                self.try_auto_focus(token, &id, index);
            }
        } else {
            self.deactivate(&id);
        }
    }

    fn reregister(
        &self,
        token: usize,
        scope: ScopeId,
        old_id: &str,
        id: String,
        active: bool,
        auto_focus: bool,
    ) {
        self.remove_entry(token, Some(old_id));
        self.register(token, scope, id, active, auto_focus);
    }

    fn update_active(&self, token: usize, id: &str, active: bool) {
        if let Some(entry) = self
            .entries
            .borrow_mut()
            .iter_mut()
            .find(|entry| entry.token == token)
        {
            entry.fresh = false;
        }
        if active {
            self.activate(id);
        } else {
            self.deactivate(id);
        }
    }

    fn mark_settled(&self, token: usize) {
        if let Some(entry) = self
            .entries
            .borrow_mut()
            .iter_mut()
            .find(|entry| entry.token == token)
        {
            entry.fresh = false;
        }
    }

    fn remove(&self, token: usize) {
        self.remove_entry(token, None);
        self.claim_pending_auto_focus();
    }

    fn remove_entry(&self, token: usize, expected_id: Option<&str>) {
        let removed_id = {
            let mut entries = self.entries.borrow_mut();
            let removed_id = entries
                .iter()
                .find(|entry| entry.token == token)
                .map(|entry| entry.id.clone())
                .or_else(|| expected_id.map(str::to_owned));
            let Some(removed_id) = removed_id else {
                return;
            };
            entries.retain(|entry| entry.token != token && (entry.fresh || entry.id != removed_id));
            removed_id
        };
        let claimed_by_replacement = self.auto_focused_token.get().is_some_and(|winner| {
            winner != token
                && self
                    .entries
                    .borrow()
                    .iter()
                    .any(|entry| entry.token == winner && entry.fresh)
        });
        if !claimed_by_replacement
            && self
                .focused
                .try_peek()
                .is_ok_and(|current| current.as_deref() == Some(removed_id.as_str()))
        {
            self.auto_focused_token.set(None);
            self.set_focused(None);
        }
    }

    pub(super) fn finish_commit(&self) {
        for entry in self.entries.borrow_mut().iter_mut() {
            entry.fresh = false;
        }
        self.auto_focused_token.set(None);
    }
}

struct Applied {
    id: String,
    active: bool,
    auto_focus: bool,
}

struct HookState {
    token: usize,
    generated_id: String,
    previous: Option<Applied>,
    raw_requested: bool,
}

/// Register a focusable component with an explicit or generated stable ID.
/// Requests raw mode only while active on a supported input stream.
// [spec:dtui:req:ink.input.focus]
pub fn use_focus(options: impl Into<FocusOptions>) -> Focus {
    let options = options.into();
    let manager = use_focus_manager();
    if manager.is_headless() {
        return Focus {
            is_focused: false,
            manager,
        };
    }
    let stdin = use_stdin();
    let state = use_hook(|| {
        Rc::new(RefCell::new(HookState {
            token: manager.0.focus.next_token(),
            generated_id: manager.0.focus.next_generated_id(),
            previous: None,
            raw_requested: false,
        }))
    });
    let cleanup_manager = manager.clone();
    let cleanup_state = state.clone();
    use_drop(move || {
        let token = cleanup_state.borrow().token;
        cleanup_manager.0.focus.remove(token);
    });

    let mut hook = state.borrow_mut();
    let id = options.id.unwrap_or_else(|| hook.generated_id.clone());
    let token = hook.token;
    let scope = dioxus_vdom::current_scope_id();

    match hook.previous.as_ref() {
        None => {
            manager
                .0
                .focus
                .register(token, scope, id.clone(), options.active, options.auto_focus);
        }
        Some(prev) if prev.id != id || prev.auto_focus != options.auto_focus => {
            let old_id = prev.id.clone();
            manager.0.focus.reregister(
                token,
                scope,
                &old_id,
                id.clone(),
                options.active,
                options.auto_focus,
            );
        }
        Some(prev) if prev.active != options.active => {
            manager.0.focus.update_active(token, &id, options.active);
        }
        Some(_) => {
            manager.0.focus.mark_settled(token);
        }
    }

    hook.previous = Some(Applied {
        id: id.clone(),
        active: options.active,
        auto_focus: options.auto_focus,
    });

    let want_raw = options.active && stdin.is_raw_mode_supported();
    if want_raw && !hook.raw_requested {
        if stdin.set_raw_mode(true).is_ok() {
            hook.raw_requested = true;
        }
    } else if !want_raw && hook.raw_requested {
        let _ = stdin.set_raw_mode(false);
        hook.raw_requested = false;
    }
    drop(hook);

    let is_focused = manager.focused_id().as_deref() == Some(id.as_str());
    Focus {
        is_focused,
        manager,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        input::{Input, Key, KeyCode},
        output::Options,
        prelude::html,
        runtime::{InputStream, Renderer},
    };
    use std::io;

    #[derive(Clone, PartialEq)]
    struct Slot {
        key: &'static str,
        id: Option<&'static str>,
        active: bool,
        auto_focus: bool,
    }

    #[component]
    fn FocusSlot(id: Option<&'static str>, active: bool, auto_focus: bool) -> Element {
        let mut options = FocusOptions::default()
            .active(active)
            .auto_focus(auto_focus);
        if let Some(id) = id {
            options = options.id(id);
        }
        let handle = use_focus(options);
        rsx! { text { "{handle.is_focused}" } }
    }

    fn list_app() -> Element {
        let slots = use_context::<Signal<Vec<Slot>>>();
        let _manager = use_focus_manager();
        rsx! {
            for slot in slots.read().iter() {
                FocusSlot {
                    key: "{slot.key}",
                    id: slot.id,
                    active: slot.active,
                    auto_focus: slot.auto_focus,
                }
            }
        }
    }

    fn mount_slots(
        initial: Vec<Slot>,
        stream: InputStream,
    ) -> (Renderer<io::Sink>, Signal<Vec<Slot>>, FocusManager) {
        let dom = VirtualDom::new(list_app);
        let slots = dom.in_scope(ScopeId::ROOT, || {
            Signal::new_in_scope(initial, ScopeId::ROOT)
        });
        dom.provide_root_context(slots);
        let renderer =
            Renderer::mount_with_streams(dom, io::sink(), stream, io::sink(), Options::default())
                .unwrap();
        let manager = renderer
            .dom
            .in_scope(ScopeId::ROOT, consume_context::<FocusManager>);
        (renderer, slots, manager)
    }

    #[test]
    fn focus_options_defaults_and_conversions() {
        assert_eq!(
            FocusOptions::default(),
            FocusOptions {
                id: None,
                active: true,
                auto_focus: false,
            }
        );
        assert_eq!(FocusOptions::from("a").id.as_deref(), Some("a"));
        assert_eq!(
            FocusOptions::from(String::from("b")).id.as_deref(),
            Some("b")
        );
        assert_eq!(FocusOptions::from(None::<&str>).id, None);
        assert_eq!(FocusOptions::from(Some("c")).id.as_deref(), Some("c"));
        assert_eq!(
            FocusOptions::from(Some(String::from("d"))).id.as_deref(),
            Some("d")
        );
    }

    #[test]
    fn generated_ids_survive_reorders_id_toggles_and_reactivation() {
        let (mut renderer, mut slots, manager) = mount_slots(
            vec![
                Slot {
                    key: "g",
                    id: None,
                    active: true,
                    auto_focus: true,
                },
                Slot {
                    key: "idle",
                    id: Some("idle"),
                    active: false,
                    auto_focus: true,
                },
                Slot {
                    key: "b",
                    id: Some("b"),
                    active: true,
                    auto_focus: false,
                },
            ],
            InputStream::from(io::empty()),
        );
        let gen0 = manager.focused_id().unwrap();
        assert!(!gen0.is_empty() && gen0 != "idle" && gen0 != "b");

        slots.set(vec![
            Slot {
                key: "b",
                id: Some("b"),
                active: true,
                auto_focus: false,
            },
            Slot {
                key: "idle",
                id: Some("idle"),
                active: false,
                auto_focus: true,
            },
            Slot {
                key: "g",
                id: None,
                active: true,
                auto_focus: true,
            },
        ]);
        renderer.render().unwrap();
        assert_eq!(manager.focused_id().as_deref(), Some(gen0.as_str()));
        manager.focus_next();
        assert_eq!(manager.focused_id().as_deref(), Some("b"));
        manager.focus_next();
        assert_eq!(manager.focused_id().as_deref(), Some(gen0.as_str()));

        slots.set(vec![
            Slot {
                key: "b",
                id: Some("b"),
                active: true,
                auto_focus: false,
            },
            Slot {
                key: "idle",
                id: Some("idle"),
                active: true,
                auto_focus: true,
            },
            Slot {
                key: "g",
                id: None,
                active: false,
                auto_focus: true,
            },
        ]);
        renderer.render().unwrap();
        assert_eq!(manager.focused_id(), None);

        slots.set(vec![
            Slot {
                key: "b",
                id: Some("b"),
                active: true,
                auto_focus: false,
            },
            Slot {
                key: "idle",
                id: Some("idle"),
                active: true,
                auto_focus: true,
            },
            Slot {
                key: "g",
                id: Some("alt"),
                active: true,
                auto_focus: true,
            },
        ]);
        renderer.render().unwrap();
        assert_eq!(manager.focused_id().as_deref(), Some("alt"));
        slots.set(vec![
            Slot {
                key: "b",
                id: Some("b"),
                active: true,
                auto_focus: false,
            },
            Slot {
                key: "idle",
                id: Some("idle"),
                active: true,
                auto_focus: true,
            },
            Slot {
                key: "g",
                id: None,
                active: true,
                auto_focus: true,
            },
        ]);
        renderer.render().unwrap();
        assert_eq!(manager.focused_id().as_deref(), Some(gen0.as_str()));
        renderer.unmount().unwrap();
    }

    #[test]
    fn keyed_replacement_and_raw_mode_requests_match_ink() {
        let transitions = Rc::new(RefCell::new(Vec::new()));
        let log = transitions.clone();
        let stream = InputStream::with_raw_mode(io::empty(), move |enabled| {
            log.borrow_mut().push(enabled);
            Ok(())
        });
        let (mut renderer, mut slots, manager) = mount_slots(
            vec![
                Slot {
                    key: "k1",
                    id: Some("same"),
                    active: true,
                    auto_focus: true,
                },
                Slot {
                    key: "other",
                    id: Some("other"),
                    active: true,
                    auto_focus: false,
                },
            ],
            stream,
        );
        assert_eq!(manager.focused_id().as_deref(), Some("same"));
        assert_eq!(*transitions.borrow(), [true]);

        slots.set(vec![
            Slot {
                key: "k2",
                id: Some("same"),
                active: true,
                auto_focus: false,
            },
            Slot {
                key: "other",
                id: Some("other"),
                active: true,
                auto_focus: false,
            },
        ]);
        renderer.render().unwrap();
        assert_eq!(manager.focused_id(), None);
        renderer
            .input(Input::Key(Key::press(KeyCode::Tab)))
            .unwrap();
        assert_eq!(manager.focused_id().as_deref(), Some("other"));
        renderer
            .input(Input::Key(Key::press(KeyCode::Tab)))
            .unwrap();
        assert_eq!(manager.focused_id().as_deref(), Some("same"));

        slots.set(vec![Slot {
            key: "s1",
            id: None,
            active: true,
            auto_focus: true,
        }]);
        renderer.render().unwrap();
        let s1 = manager.focused_id().unwrap();
        slots.set(vec![Slot {
            key: "s2",
            id: None,
            active: true,
            auto_focus: true,
        }]);
        renderer.render().unwrap();
        let s2 = manager.focused_id().unwrap();
        assert_ne!(s1, s2);
        assert_eq!(*transitions.borrow(), [true]);

        slots.set(vec![Slot {
            key: "s2",
            id: None,
            active: false,
            auto_focus: true,
        }]);
        renderer.render().unwrap();
        assert_eq!(*transitions.borrow(), [true, false]);
        renderer.unmount().unwrap();
    }
}
