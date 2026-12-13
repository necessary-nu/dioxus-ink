use dioxus_core::{
    dioxus_vdom::{
        ComponentFunction, Properties, VComponent,
        view::{ViewExt, ViewKeyExt},
    },
    prelude::*,
};
use std::{
    cell::{Ref, RefCell, RefMut},
    io::{self, Write},
    rc::Rc,
};

// [spec:dtui:req:ink.runtime.sessions]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OutputKey {
    ProcessStdout,
    Pointer(usize),
    Custom(u64),
}

// [spec:dtui:req:ink.runtime.sessions]
pub trait SessionOutput: Write + 'static {
    fn output_key(&self) -> OutputKey;
}

impl SessionOutput for io::Stdout {
    fn output_key(&self) -> OutputKey {
        OutputKey::ProcessStdout
    }
}

/// Cloneable writer handle whose clones share one stream identity in the session registry.
// [spec:dtui:req:ink.runtime.sessions]
pub struct SharedOutput<W>(Rc<RefCell<W>>);

impl<W> SharedOutput<W> {
    pub fn borrow(&self) -> Ref<'_, W> {
        self.0.borrow()
    }

    pub fn borrow_mut(&self) -> RefMut<'_, W> {
        self.0.borrow_mut()
    }
}

impl<W> From<W> for SharedOutput<W> {
    fn from(writer: W) -> Self {
        Self(Rc::new(RefCell::new(writer)))
    }
}

impl<W: Default> Default for SharedOutput<W> {
    fn default() -> Self {
        Self(Rc::new(RefCell::new(W::default())))
    }
}

impl<W> Clone for SharedOutput<W> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<W: Write> Write for SharedOutput<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.borrow_mut().flush()
    }
}

impl<W: Write + 'static> SessionOutput for SharedOutput<W> {
    fn output_key(&self) -> OutputKey {
        OutputKey::Pointer(Rc::as_ptr(&self.0) as usize)
    }
}

// [spec:dtui:req:ink.runtime.sessions]
pub struct KeyedOutput<W> {
    pub key: OutputKey,
    pub writer: W,
}

impl<W: Write> Write for KeyedOutput<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.writer.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
}

impl<W: Write + 'static> SessionOutput for KeyedOutput<W> {
    fn output_key(&self) -> OutputKey {
        self.key
    }
}

#[derive(Props, Clone)]
struct ElementWrapperProps {
    render: Rc<dyn Fn() -> Element>,
}

impl PartialEq for ElementWrapperProps {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

fn root_element_wrapper(props: ElementWrapperProps) -> Element {
    let element = (props.render)()?;
    if element.root_child_count() == 0 {
        return Ok(VNode::placeholder());
    }
    Ok(element)
}

fn effective_key(key: Option<String>) -> Option<String> {
    Some(match key {
        Some(key) => format!("k:{key}"),
        None => "u:".to_owned(),
    })
}

// [spec:dtui:req:ink.runtime.sessions]
#[derive(Clone)]
pub struct Root {
    build: Rc<dyn Fn(Option<String>) -> Element>,
    key: Option<String>,
}

impl Root {
    pub fn component<M: 'static>(
        component: impl ComponentFunction<(), M> + Copy + 'static,
    ) -> Self {
        let name = std::any::type_name_of_val(&component);
        Self {
            build: Rc::new(move |key| {
                let comp = VComponent::new(component, (), name);
                Ok(ViewExt::into_vnode(comp.key(effective_key(key))))
            }),
            key: None,
        }
    }

    pub fn with_props<P, M>(
        component: impl ComponentFunction<P, M> + Copy + 'static,
        props: P,
    ) -> Self
    where
        P: Properties + Clone + 'static,
        M: 'static,
    {
        let name = std::any::type_name_of_val(&component);
        Self {
            build: Rc::new(move |key| {
                let comp = VComponent::new(component, props.clone(), name);
                Ok(ViewExt::into_vnode(comp.key(effective_key(key))))
            }),
            key: None,
        }
    }

    pub fn element(render: impl Fn() -> Element + 'static) -> Self {
        let render: Rc<dyn Fn() -> Element> = Rc::new(render);
        Self {
            build: Rc::new(move |key| {
                let props = ElementWrapperProps {
                    render: render.clone(),
                };
                Ok(ViewExt::into_vnode(
                    VComponent::new(root_element_wrapper, props, "root").key(effective_key(key)),
                ))
            }),
            key: None,
        }
    }

    /// Assign a root key; changing the key on `rerender` unmounts the previous root subtree.
    pub fn with_key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    fn render(&self) -> Element {
        (self.build)(self.key.clone())
    }
}

impl From<fn() -> Element> for Root {
    fn from(component: fn() -> Element) -> Self {
        let name = std::any::type_name_of_val(&component);
        Self {
            build: Rc::new(move |key| {
                let comp = VComponent::new(component, (), name);
                Ok(ViewExt::into_vnode(comp.key(effective_key(key))))
            }),
            key: None,
        }
    }
}

impl From<VNode> for Root {
    fn from(node: VNode) -> Self {
        let render: Rc<dyn Fn() -> Element> = Rc::new(move || Ok(node.clone()));
        Self {
            build: Rc::new(move |key| {
                let props = ElementWrapperProps {
                    render: render.clone(),
                };
                Ok(ViewExt::into_vnode(
                    VComponent::new(root_element_wrapper, props, "root").key(effective_key(key)),
                ))
            }),
            key: None,
        }
    }
}

#[derive(Clone)]
pub(crate) struct RootSlot {
    current: Rc<RefCell<Root>>,
    version: Signal<u64>,
}

impl RootSlot {
    fn new(root: Root) -> Self {
        Self {
            current: Rc::new(RefCell::new(root)),
            version: Signal::new_in_scope(0, ScopeId::ROOT),
        }
    }

    pub(super) fn replace(&mut self, root: Root) {
        *self.current.borrow_mut() = root;
        let next = self.version.peek().wrapping_add(1);
        self.version.set(next);
    }
}

// Named `root` so `errors::capture_component_stack` excludes the internal session shell.
fn root() -> Element {
    let slot = consume_context::<RootSlot>();
    let _version = slot.version.read();
    let current = slot.current.borrow().clone();
    let child = current.render()?;
    rsx! { {std::iter::once(child)} }
}

pub(super) fn build_root_dom(initial: Root) -> (VirtualDom, RootSlot) {
    let dom = VirtualDom::new(root);
    let slot = dom.in_scope(ScopeId::ROOT, || RootSlot::new(initial));
    dom.provide_root_context(slot.clone());
    (dom, slot)
}
