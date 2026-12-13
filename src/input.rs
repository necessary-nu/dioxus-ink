use dioxus_core::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

mod focus;
mod keypress;
mod kitty;
mod parser;
pub(crate) use focus::finish_focus_commit;
pub use focus::{Focus, FocusOptions, use_focus};
pub(crate) use keypress::{DecodedEvent, decode_event, decode_key};
pub use kitty::{
    KITTY_QUERY_TIMEOUT, KittyFlags, KittyKeyboardMode, KittyKeyboardOptions, KittyModifiers,
};
pub(crate) use parser::{InputParser, PENDING_ESCAPE_DELAY};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyCode {
    Char(char),
    Text(String),
    Enter,
    Escape,
    Tab,
    Backspace,
    Delete,
    Insert,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    Function(u8),
    Clear,
    Null,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyKind {
    #[default]
    Press,
    Repeat,
    Release,
}

// [spec:dtui:req:ink.input.keys]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub code: KeyCode,
    pub kind: KeyKind,
    pub event_type: Option<KeyKind>,
    pub input: String,
    pub shifted_key: Option<char>,
    pub base_layout_key: Option<char>,
    pub shift: bool,
    pub ctrl: bool,
    pub meta: bool,
    pub super_key: bool,
    pub hyper: bool,
    pub caps_lock: bool,
    pub num_lock: bool,
}

// [spec:dtui:req:ink.input.keys]
impl Key {
    pub fn press(code: KeyCode) -> Self {
        let input = match &code {
            KeyCode::Char(c) => c.to_string(),
            KeyCode::Text(text) => text.clone(),
            KeyCode::Enter => "\r".to_owned(),
            _ => String::new(),
        };
        Self {
            code,
            kind: KeyKind::Press,
            event_type: None,
            input,
            shifted_key: None,
            base_layout_key: None,
            shift: false,
            ctrl: false,
            meta: false,
            super_key: false,
            hyper: false,
            caps_lock: false,
            num_lock: false,
        }
    }

    pub fn input(&self) -> &str {
        &self.input
    }

    pub fn is_release(&self) -> bool {
        self.event_type == Some(KeyKind::Release) || self.kind == KeyKind::Release
    }

    pub(crate) fn is_ctrl_c(&self) -> bool {
        self.ctrl && !self.is_release() && matches!(self.code, KeyCode::Char('c' | 'C'))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    Key(Key),
    Paste(String),
}

#[derive(Clone)]
enum Target {
    Key(Callback<Key>),
    Paste(Callback<String>),
}

#[derive(Clone)]
struct Registration {
    token: usize,
    scope: ScopeId,
    active: bool,
    target: Target,
}

struct State {
    next: Cell<usize>,
    registrations: RefCell<Vec<Registration>>,
    focus: focus::Registry,
}

impl State {
    fn register(&self, entry: Registration) -> Option<Registration> {
        let mut entries = self.registrations.borrow_mut();
        if let Some(slot) = entries.iter_mut().find(|r| r.token == entry.token) {
            return Some(std::mem::replace(slot, entry));
        }
        // Ink installs child effects before their parents. Updating a keyed child
        // must leave it in its original position.
        let runtime = dioxus_vdom::Runtime::current();
        let ancestors = std::iter::successors(runtime.parent_scope(entry.scope), |&scope| {
            runtime.parent_scope(scope)
        });
        let index = ancestors
            .filter_map(|scope| entries.iter().position(|r| r.scope == scope))
            .min()
            .unwrap_or(entries.len());
        entries.insert(index, entry);
        None
    }
}

/// One per VirtualDom. Focus follows hook registration order across keyed moves.
#[derive(Clone)]
pub struct FocusManager(Rc<State>);

pub fn use_focus_manager() -> FocusManager {
    use_root_context(|| {
        FocusManager(Rc::new(State {
            next: Cell::new(0),
            registrations: RefCell::default(),
            focus: focus::Registry::new(),
        }))
    })
}

// [spec:dtui:req:input.focus]
impl FocusManager {
    pub fn focused_id(&self) -> Option<String> {
        self.0.focus.focused_id()
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.0.focus.set_enabled(enabled);
    }

    pub fn focus(&self, id: &str) -> bool {
        self.0.focus.focus(id)
    }

    pub fn focus_next(&self) {
        self.0.focus.traverse(false);
    }

    pub fn focus_previous(&self) {
        self.0.focus.traverse(true);
    }

    fn dispatch(&self, event: Input) {
        if let Input::Key(k) = &event
            && !k.is_release()
            && !(k.ctrl || k.meta || k.super_key || k.hyper)
        {
            match k.code {
                KeyCode::Tab => self.0.focus.traverse(k.shift),
                KeyCode::Escape if !k.shift => self.0.focus.clear(),
                _ => {}
            }
        }
        // Release the registry borrow before calling application code.
        let listeners: Vec<_> = self
            .0
            .registrations
            .borrow()
            .iter()
            .filter(|r| r.active)
            .map(|r| r.target.clone())
            .collect();
        for listener in listeners {
            match (&event, listener) {
                (Input::Key(key), Target::Key(handler)) => handler.call(key.clone()),
                (Input::Paste(text), Target::Paste(handler)) => handler.call(text.clone()),
                _ => {}
            }
        }
    }
}

fn use_registration(active: bool, target: Target) -> FocusManager {
    let manager = use_focus_manager();
    let token = use_hook(|| {
        let next = manager.0.next.get();
        manager.0.next.set(next + 1);
        next
    });
    let cleanup = manager.clone();
    use_drop(move || {
        cleanup
            .0
            .registrations
            .borrow_mut()
            .retain(|r| r.token != token);
    });
    manager.0.register(Registration {
        token,
        scope: dioxus_vdom::current_scope_id(),
        active,
        target,
    });
    manager
}

// [spec:dtui:req:ink.input.keys]
pub fn use_input(active: bool, handler: impl FnMut(Key) + 'static) {
    let callback = use_callback(handler);
    use_registration(active, Target::Key(callback));
}

// [spec:dtui:req:ink.input.keys]
pub fn use_input_with_text(active: bool, mut handler: impl FnMut(&str, Key) + 'static) {
    use_input(active, move |key| {
        let text = key.input.clone();
        handler(&text, key);
    });
}

pub fn use_paste(active: bool, handler: impl FnMut(String) + 'static) {
    let callback = use_callback(handler);
    use_registration(active, Target::Paste(callback));
}

pub(crate) fn input_active(dom: &VirtualDom) -> bool {
    dom.in_scope(ScopeId::ROOT, try_consume_context::<FocusManager>)
        .is_some_and(|manager| {
            manager
                .0
                .registrations
                .borrow()
                .iter()
                .any(|entry| entry.active)
        })
}

pub(crate) fn paste_active(dom: &VirtualDom) -> bool {
    dom.in_scope(ScopeId::ROOT, try_consume_context::<FocusManager>)
        .is_some_and(|manager| {
            manager
                .0
                .registrations
                .borrow()
                .iter()
                .any(|entry| entry.active && matches!(entry.target, Target::Paste(_)))
        })
}

/// Render pending component changes between events so removed handlers cannot fire.
// [spec:dtui:req:input.focus]
pub fn dispatch_input(dom: &mut VirtualDom, event: Input) {
    dom.in_scope(ScopeId::ROOT, || {
        if let Some(manager) = try_consume_context::<FocusManager>() {
            manager.dispatch(event);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{prelude::html, tree::TerminalTree};

    #[derive(Clone, Default)]
    struct Log(Rc<RefCell<Vec<String>>>);

    #[component]
    fn Field(id: &'static str, active: bool) -> Element {
        let focused = use_focus(
            FocusOptions::default()
                .id(id)
                .active(active)
                .auto_focus(id == "a"),
        )
        .is_focused;
        let keys = consume_context::<Log>();
        let paste = keys.clone();
        use_input(active, move |key| {
            keys.0.borrow_mut().push(format!("{id} {:?}", key.code));
        });
        use_paste(active, move |s| {
            paste.0.borrow_mut().push(format!("{id} {s}"));
        });
        rsx! { text { "{id} {focused}" } }
    }

    fn form() -> Element {
        let step = use_signal(|| 0);
        provide_context(step);
        rsx! {
            Field { id: "a", active: step() == 0 }
            Field { id: "b", active: false }
            if step() < 2 { Field { id: "c", active: true } }
            Field { id: "d", active: true }
        }
    }

    fn mount() -> (VirtualDom, TerminalTree, FocusManager, Log) {
        let log = Log::default();
        let mut dom = VirtualDom::new(form);
        dom.provide_root_context(log.clone());
        let mut tree = TerminalTree::default();
        dom.rebuild(&mut tree);
        let manager = dom.in_scope(ScopeId::ROOT, consume_context::<FocusManager>);
        (dom, tree, manager, log)
    }

    fn change(dom: &mut VirtualDom, tree: &mut TerminalTree, step: i32) {
        dom.in_scope(ScopeId::APP, || consume_context::<Signal<i32>>().set(step));
        dom.render_immediate(tree);
    }

    // [spec:dtui:req:input.focus/test]
    #[test]
    fn input_and_focus_follow_active_registrations() -> Result<(), String> {
        struct Trace {
            focus: Vec<String>,
            events: Vec<String>,
        }

        fn exercise() -> Trace {
            let (mut dom, mut tree, manager, log) = mount();
            let current = || manager.focused_id().unwrap_or_default();
            let mut focus = vec![current()];
            let mut tab = Key::press(KeyCode::Tab);
            for shift in [false, true, true, false] {
                tab.shift = shift;
                dispatch_input(&mut dom, Input::Key(tab.clone()));
                dom.render_immediate(&mut tree);
                focus.push(current());
            }
            log.0.borrow_mut().clear();
            dispatch_input(&mut dom, Input::Key(Key::press(KeyCode::Enter)));
            change(&mut dom, &mut tree, 1);
            focus.push(current());
            dispatch_input(&mut dom, Input::Paste("xy\nz".into()));
            manager.focus_next();
            focus.push(current());
            change(&mut dom, &mut tree, 2);
            focus.push(current());
            manager.focus_previous();
            focus.push(current());
            dispatch_input(&mut dom, Input::Key(Key::press(KeyCode::Down)));
            let events = log.0.take();
            Trace { focus, events }
        }

        fn assert_trace(Trace { focus, events }: Trace) -> Result<(), String> {
            if focus != ["a", "c", "a", "d", "a", "", "c", "", "d"] {
                return Err(format!("focus order {focus:?}"));
            }
            if events
                != [
                    "a Enter", "c Enter", "d Enter", "c xy\nz", "d xy\nz", "d Down",
                ]
            {
                return Err(format!("event order {events:?}"));
            }
            Ok(())
        }
        assert_trace(exercise())
    }

    #[test]
    fn modified_tab_release_and_disabled_focus() {
        let (mut dom, mut tree, manager, log) = mount();
        assert!(!manager.focus("b"));
        assert!(manager.focus("c"));
        let mut key = Key::press(KeyCode::Tab);
        key.kind = KeyKind::Release;
        dispatch_input(&mut dom, Input::Key(key.clone()));
        key.kind = KeyKind::Press;
        key.ctrl = true;
        dispatch_input(&mut dom, Input::Key(key));
        dom.render_immediate(&mut tree);
        assert_eq!(manager.focused_id().as_deref(), Some("c"));
        assert_eq!(log.0.borrow().len(), 6);
        manager.set_enabled(false);
        manager.focus_next();
        assert!(manager.focused_id().is_none());
        manager.set_enabled(true);
        manager.focus_previous();
        assert_eq!(manager.focused_id().as_deref(), Some("d"));
        dispatch_input(&mut dom, Input::Key(Key::press(KeyCode::Escape)));
        assert!(manager.focused_id().is_none());
    }
}
