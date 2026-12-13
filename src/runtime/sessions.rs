mod root;
#[cfg(test)]
mod tests;

pub(super) use root::RootSlot;
pub use root::{KeyedOutput, OutputKey, Root, SessionOutput, SharedOutput};

use super::{
    App, ExitResult, ExitWaiter, FrameOptions, InputStream, RenderFlush, Renderer, Update,
};
use crate::{Frame, input::Input, tree::TerminalTree};
use dioxus_core::prelude::*;
use root::build_root_dom;
use std::{
    cell::{Cell, Ref, RefCell, RefMut},
    collections::HashMap,
    io::{self, Write},
    rc::{Rc, Weak},
    time::Duration,
};

/// Exact warning Ink 8.0.0 writes to native stderr when mounting twice on a live stdout.
// [spec:dtui:req:ink.runtime.sessions]
pub const REUSE_WARNING: &str = "Warning: render() was called again for the same stdout before the previous Ink instance was unmounted. Reusing stdout across multiple render() calls is unsupported. Call unmount() first.\n";

type SharedRenderer = Rc<RefCell<Renderer<Box<dyn Write>>>>;

struct RegistryEntry {
    id: u64,
    renderer: Weak<RefCell<Renderer<Box<dyn Write>>>>,
}

thread_local! {
    static NEXT_SESSION_ID: Cell<u64> = const { Cell::new(1) };
    static LIVE_SESSIONS: RefCell<HashMap<OutputKey, RegistryEntry>> = RefCell::new(HashMap::new());
}

#[cfg(test)]
thread_local! {
    pub(super) static TEST_WARNING_SINK: RefCell<Option<Rc<RefCell<Vec<u8>>>>> =
        const { RefCell::new(None) };
}

fn emit_reuse_warning() {
    #[cfg(test)]
    {
        let captured = TEST_WARNING_SINK.with(|sink| {
            let slot = sink.borrow();
            if let Some(buf) = slot.as_ref() {
                buf.borrow_mut().extend_from_slice(REUSE_WARNING.as_bytes());
                true
            } else {
                false
            }
        });
        if captured {
            return;
        }
    }
    // Write directly to native stderr so a custom stderr or alternate screen cannot swallow it.
    let mut stderr = io::stderr();
    let _ = stderr.write_all(REUSE_WARNING.as_bytes());
    let _ = stderr.flush();
}

pub(super) struct Registration {
    key: OutputKey,
    id: u64,
}

impl Drop for Registration {
    fn drop(&mut self) {
        LIVE_SESSIONS.with(|sessions| {
            let mut map = sessions.borrow_mut();
            if map.get(&self.key).is_some_and(|entry| entry.id == self.id) {
                map.remove(&self.key);
            }
        });
    }
}

fn lookup_live(key: OutputKey) -> Option<SharedRenderer> {
    LIVE_SESSIONS.with(|sessions| {
        let mut map = sessions.borrow_mut();
        let live = map
            .get(&key)
            .and_then(|entry| entry.renderer.upgrade())
            .filter(|renderer| !renderer.borrow().exit.is_started());
        if live.is_none() {
            map.remove(&key);
        }
        live
    })
}

fn register_live(key: OutputKey, renderer: &SharedRenderer) {
    let id = NEXT_SESSION_ID.with(|next| {
        let current = next.get();
        next.set(current.wrapping_add(1));
        current
    });
    renderer.borrow_mut().registration = Some(Registration { key, id });
    LIVE_SESSIONS.with(|sessions| {
        sessions.borrow_mut().insert(
            key,
            RegistryEntry {
                id,
                renderer: Rc::downgrade(renderer),
            },
        );
    });
}

impl<W: Write> Renderer<W> {
    // [spec:dtui:req:ink.runtime.sessions]
    pub fn mount_root(
        root: impl Into<Root>,
        writer: W,
        config: impl Into<FrameOptions>,
    ) -> io::Result<Self> {
        let (dom, slot) = build_root_dom(root.into());
        Self::mount_internal(
            dom,
            Some(slot),
            writer,
            InputStream::process(),
            io::stderr(),
            config,
        )
    }

    // [spec:dtui:req:ink.runtime.sessions]
    pub fn mount_root_with_streams(
        root: impl Into<Root>,
        writer: W,
        stdin: impl Into<InputStream>,
        stderr: impl Write + 'static,
        config: impl Into<FrameOptions>,
    ) -> io::Result<Self> {
        let (dom, slot) = build_root_dom(root.into());
        Self::mount_internal(dom, Some(slot), writer, stdin, stderr, config)
    }

    // [spec:dtui:req:ink.runtime.sessions]
    pub fn rerender(&mut self, root: impl Into<Root>) -> io::Result<()> {
        if self.exit.is_started() {
            return Ok(());
        }
        let next = root.into();
        if let Some(slot) = &mut self.root_slot {
            slot.replace(next);
            if !self.app.concurrent.peek().is_mounted() || self.output.options.concurrent {
                if self.output.options.concurrent {
                    self.app.concurrent.write().mark_rerender();
                }
                return Ok(());
            }
            return self.update_commit(Update::Scheduled, true, true);
        }
        // A Renderer created from a raw VirtualDom installs a replaceable root shell on first rerender.
        let (dom, slot) = build_root_dom(next);
        let mut app = dom.in_scope(ScopeId::ROOT, || App::new(self.output.options));
        app.requests.write().flush = self.flush.queue();
        dom.provide_root_context(app);
        self.stdin.reinstall(&dom);
        self.app = app;
        self.root_slot = Some(slot);
        self.tree = TerminalTree::default();
        self.dom = dom;
        if !self.output.options.concurrent {
            self.mount_tree()?;
        }
        Ok(())
    }

    /// Repeated cleanup calls are harmless.
    // [spec:dtui:req:ink.runtime.sessions]
    pub fn cleanup(&mut self) -> io::Result<()> {
        if self.exit.is_started() {
            return self.try_finish_shutdown();
        }
        self.start_teardown();
        self.try_finish_shutdown()
    }
}

// [spec:dtui:req:ink.runtime.sessions]
#[derive(Clone)]
pub struct Session {
    inner: SharedRenderer,
}

fn mount_session(
    root: Root,
    writer: impl SessionOutput,
    stdin: impl Into<InputStream>,
    stderr: impl Write + 'static,
    config: impl Into<FrameOptions>,
) -> io::Result<Session> {
    let key = writer.output_key();
    let boxed: Box<dyn Write> = Box::new(writer);
    let renderer = Renderer::mount_root_with_streams(root, boxed, stdin, stderr, config)?;
    let still_live = !renderer.exit.is_started();
    let shared = Rc::new(RefCell::new(renderer));
    if still_live {
        register_live(key, &shared);
    }
    Ok(Session { inner: shared })
}

/// Reuses any live session registered for the same [`OutputKey`] and warns on native stderr.
// [spec:dtui:req:ink.runtime.sessions]
pub fn render(
    root: impl Into<Root>,
    writer: impl SessionOutput,
    config: impl Into<FrameOptions>,
) -> io::Result<Session> {
    let key = writer.output_key();
    let root = root.into();
    if let Some(existing) = lookup_live(key) {
        emit_reuse_warning();
        existing.borrow_mut().rerender(root)?;
        return Ok(Session { inner: existing });
    }
    mount_session(root, writer, InputStream::process(), io::stderr(), config)
}

// [spec:dtui:req:ink.runtime.sessions]
pub fn render_with_streams(
    root: impl Into<Root>,
    writer: impl SessionOutput,
    stdin: impl Into<InputStream>,
    stderr: impl Write + 'static,
    config: impl Into<FrameOptions>,
) -> io::Result<Session> {
    let key = writer.output_key();
    let root = root.into();
    if let Some(existing) = lookup_live(key) {
        emit_reuse_warning();
        existing.borrow_mut().rerender(root)?;
        return Ok(Session { inner: existing });
    }
    mount_session(root, writer, stdin, stderr, config)
}

impl Session {
    pub fn borrow(&self) -> Ref<'_, Renderer<Box<dyn Write>>> {
        self.inner.borrow()
    }

    pub fn borrow_mut(&self) -> RefMut<'_, Renderer<Box<dyn Write>>> {
        self.inner.borrow_mut()
    }

    // [spec:dtui:req:ink.runtime.sessions]
    pub fn rerender(&self, root: impl Into<Root>) -> io::Result<()> {
        self.inner.borrow_mut().rerender(root)
    }

    // [spec:dtui:req:ink.runtime.sessions]
    pub fn cleanup(&self) -> io::Result<()> {
        self.inner.borrow_mut().cleanup()
    }

    /// Repeated unmount calls return the settled exit code without repeating teardown.
    // [spec:dtui:req:ink.runtime.sessions]
    pub fn unmount(&self) -> io::Result<i32> {
        let mut renderer = self.inner.borrow_mut();
        if renderer.exit.is_settled() {
            return renderer.exit.finish().into_code();
        }
        if !renderer.exit.is_started() {
            renderer.start_teardown();
        }
        renderer.complete_shutdown()?.into_code()
    }

    pub fn clear(&self) -> io::Result<()> {
        self.inner.borrow_mut().clear()
    }

    pub fn input(&self, input: Input) -> io::Result<()> {
        self.inner.borrow_mut().input(input)
    }

    pub fn read_input(&self) -> io::Result<bool> {
        self.inner.borrow_mut().read_input()
    }

    pub fn tick(&self, elapsed: Duration) -> io::Result<()> {
        self.inner.borrow_mut().tick(elapsed)
    }

    pub fn wait_until_render_flush(&self) -> io::Result<()> {
        self.inner.borrow_mut().wait_until_render_flush()
    }

    // [spec:dtui:req:ink.runtime.pending]
    pub fn render_flush_waiter(&self) -> RenderFlush {
        self.inner.borrow().render_flush_waiter()
    }

    pub fn wait_until_exit(&self) -> io::Result<ExitResult> {
        self.inner.borrow_mut().wait_until_exit()
    }

    pub fn exit_waiter(&self) -> ExitWaiter {
        self.inner.borrow().exit_waiter()
    }

    pub fn exited(&self) -> bool {
        self.inner.borrow().exited()
    }

    pub fn same_session(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }

    pub fn with_frame<R>(&self, f: impl FnOnce(&Frame) -> R) -> R {
        f(&self.inner.borrow().frame)
    }
}
