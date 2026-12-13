use dioxus_core::prelude::*;
use std::rc::Rc;

mod focus;
mod keypress;
mod kitty;
mod listeners;
mod mouse;
mod parser;
pub use focus::{Focus, FocusOptions, use_focus};
#[cfg(test)]
pub(crate) use keypress::decode_event;
pub(crate) use keypress::{DecodedEvent, decode_event_with_mouse, decode_key};
pub use kitty::{
    KITTY_QUERY_TIMEOUT, KittyFlags, KittyKeyboardMode, KittyKeyboardOptions, KittyModifiers,
};
pub use listeners::{InputOptions, use_input, use_input_with_text, use_mouse, use_paste};
pub use mouse::{Mouse, MouseButton, MouseKind};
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
    Mouse(Mouse),
}

struct State {
    headless: bool,
    listeners: listeners::Registry,
    focus: focus::Registry,
}

/// One per VirtualDom. Focus follows hook registration order across keyed moves.
#[derive(Clone)]
pub struct FocusManager(Rc<State>);

pub fn use_focus_manager() -> FocusManager {
    use_root_context(|| {
        FocusManager(Rc::new(State {
            headless: false,
            listeners: listeners::Registry::new(),
            focus: focus::Registry::new(),
        }))
    })
}

// [spec:dtui:req:input.focus]
// [spec:dtui:req:ink.input.navigation]
impl FocusManager {
    // [spec:dtui:req:ink.runtime.string]
    pub(crate) fn headless() -> Self {
        Self(Rc::new(State {
            headless: true,
            listeners: listeners::Registry::new(),
            focus: focus::Registry::new(),
        }))
    }

    pub(super) fn is_headless(&self) -> bool {
        self.0.headless
    }

    pub fn focused_id(&self) -> Option<String> {
        if self.0.headless {
            return None;
        }
        self.0.focus.focused_id()
    }

    pub fn set_enabled(&self, enabled: bool) {
        if self.0.headless {
            return;
        }
        self.0.focus.set_enabled(enabled);
    }

    pub fn enable_focus(&self) {
        self.set_enabled(true);
    }

    pub fn disable_focus(&self) {
        self.set_enabled(false);
    }

    pub fn focus(&self, id: &str) -> bool {
        if self.0.headless {
            return false;
        }
        self.0.focus.focus(id)
    }

    pub fn focus_next(&self) {
        if self.0.headless {
            return;
        }
        self.0.focus.traverse(false);
    }

    pub fn focus_previous(&self) {
        if self.0.headless {
            return;
        }
        self.0.focus.traverse(true);
    }

    fn dispatch(&self, event: Input) {
        let event = match event {
            Input::Paste(text) if !self.0.listeners.has_paste() => Input::Key(decode_key(&text)),
            other => other,
        };
        if let Input::Key(k) = &event {
            self.0.focus.handle_key(k);
        }
        // Release the registry borrow before calling application code.
        let listeners = self.0.listeners.snapshot();
        for listener in listeners {
            match (&event, listener) {
                (Input::Key(key), listeners::Target::Key(handler)) => handler.call(key.clone()),
                (Input::Paste(text), listeners::Target::Paste(handler)) => {
                    handler.call(text.clone())
                }
                (Input::Mouse(mouse), listeners::Target::Mouse(handler)) => handler.call(*mouse),
                _ => {}
            }
        }
    }
}

pub(crate) fn input_active(dom: &VirtualDom) -> bool {
    dom.in_scope(ScopeId::ROOT, try_consume_context::<FocusManager>)
        .is_some_and(|manager| manager.0.listeners.has_any())
}

pub(crate) fn paste_active(dom: &VirtualDom) -> bool {
    dom.in_scope(ScopeId::ROOT, try_consume_context::<FocusManager>)
        .is_some_and(|manager| manager.0.listeners.has_paste())
}

pub(crate) fn mouse_active(dom: &VirtualDom) -> bool {
    dom.in_scope(ScopeId::ROOT, try_consume_context::<FocusManager>)
        .is_some_and(|manager| manager.0.listeners.has_mouse())
}

// [spec:dtui:req:ink.input.paste]
pub(crate) fn resolve_event(dom: &VirtualDom, event: Input) -> Input {
    match event {
        Input::Paste(text) if !paste_active(dom) => Input::Key(decode_key(&text)),
        other => other,
    }
}

pub(crate) fn finish_commit(dom: &VirtualDom) {
    dom.in_scope(ScopeId::ROOT, || {
        if let Some(manager) = try_consume_context::<FocusManager>() {
            manager.0.focus.finish_commit();
            manager.0.listeners.finish_commit();
        }
    });
}

/// Render pending component changes between events so removed handlers cannot fire.
// [spec:dtui:req:input.focus]
pub fn dispatch_input(dom: &mut VirtualDom, event: Input) {
    dom.in_scope(ScopeId::ROOT, || {
        if let Some(manager) = try_consume_context::<FocusManager>() {
            manager.0.listeners.finish_commit();
            manager.dispatch(event);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{prelude::html, tree::TerminalTree};
    use std::cell::RefCell;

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
        assert!(!manager.focus("missing"));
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

        manager.disable_focus();
        assert!(manager.focused_id().is_none());
        dispatch_input(&mut dom, Input::Key(Key::press(KeyCode::Tab)));
        assert!(manager.focused_id().is_none());
        manager.focus_next();
        assert_eq!(manager.focused_id().as_deref(), Some("a"));
        manager.focus_previous();
        assert_eq!(manager.focused_id().as_deref(), Some("d"));
        assert!(manager.focus("c"));
        assert_eq!(manager.focused_id().as_deref(), Some("c"));
        dispatch_input(&mut dom, Input::Key(Key::press(KeyCode::Escape)));
        assert_eq!(manager.focused_id().as_deref(), Some("c"));

        manager.enable_focus();
        assert_eq!(manager.focused_id().as_deref(), Some("c"));
        dispatch_input(&mut dom, Input::Key(Key::press(KeyCode::Escape)));
        assert!(manager.focused_id().is_none());
        manager.focus_previous();
        assert_eq!(manager.focused_id().as_deref(), Some("d"));
    }

    #[test]
    fn direct_dispatch_routes_unhandled_paste_to_input() {
        fn keys_only() -> Element {
            let _ = use_focus(FocusOptions::default().id("first").auto_focus(true));
            let _ = use_focus(FocusOptions::default().id("second"));
            let log = consume_context::<Log>();
            use_input_with_text(InputOptions::default(), move |text, key| {
                log.0.borrow_mut().push(format!("{text:?}:{:?}", key.code));
            });
            rsx! {}
        }
        let log = Log::default();
        let mut dom = VirtualDom::new(keys_only);
        dom.provide_root_context(log.clone());
        let mut tree = TerminalTree::default();
        dom.rebuild(&mut tree);
        let manager = dom.in_scope(ScopeId::ROOT, consume_context::<FocusManager>);
        dispatch_input(&mut dom, Input::Paste("hi\nthere".into()));
        dispatch_input(&mut dom, Input::Paste("\t".into()));
        assert_eq!(manager.focused_id().as_deref(), Some("second"));
        dispatch_input(&mut dom, Input::Paste("\x1b".into()));
        assert!(manager.focused_id().is_none());
        assert_eq!(
            log.0.take(),
            vec![
                "\"hi\\nthere\":Text(\"hi\\nthere\")",
                "\"\":Tab",
                "\"\":Escape",
            ]
        );
    }
}
