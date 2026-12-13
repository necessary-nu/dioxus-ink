use super::{
    App, Completion, Host, NESTED_SUSPEND_ERROR, PendingRequest, PendingResume, Queue, Renderer,
    ResolveFn, SuspendFuture,
};
use dioxus_core::prelude::ReadableExt;
use std::{
    cell::Cell,
    fmt,
    io::{self, Write},
};

struct ManualHandle {
    queue: Queue,
    id: u64,
}

/// Manual terminal suspension handle returned by [`App::suspend_terminal_manual`].
///
/// Call [`Self::resume`] to restore terminal modes and await completion of the forced
/// repaint, or drop the handle at scope exit to restore the terminal automatically.
// [spec:dtui:req:ink.runtime.resume]
pub struct TerminalSuspension {
    inner: Option<ManualHandle>,
    resumed: Cell<bool>,
}

impl TerminalSuspension {
    pub(super) fn noop() -> Self {
        Self {
            inner: None,
            resumed: Cell::new(false),
        }
    }

    pub(super) fn live(queue: Queue, id: u64) -> Self {
        Self {
            inner: Some(ManualHandle { queue, id }),
            resumed: Cell::new(false),
        }
    }

    pub fn is_resumed(&self) -> bool {
        self.resumed.get()
    }

    /// Restore terminal ownership and wait for the forced repaint flush to complete.
    ///
    /// Subsequent calls on the same handle resolve immediately without touching terminal
    /// state or interfering with later suspensions.
    // [spec:dtui:req:ink.runtime.resume]
    pub fn resume(&self) -> SuspendFuture<()> {
        if self.resumed.replace(true) {
            return SuspendFuture::ready(Ok(()));
        }
        let Some(handle) = &self.inner else {
            return SuspendFuture::ready(Ok(()));
        };
        handle.queue.request_manual_resume(handle.id)
    }
}

// [spec:dtui:req:ink.runtime.resume]
impl Drop for TerminalSuspension {
    fn drop(&mut self) {
        if self.resumed.replace(true) {
            return;
        }
        if let Some(handle) = &self.inner {
            handle.queue.request_manual_drop_resume(handle.id);
        }
    }
}

impl fmt::Debug for TerminalSuspension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TerminalSuspension")
            .field("resumed", &self.resumed.get())
            .finish()
    }
}

impl Queue {
    // [spec:dtui:req:ink.runtime.resume]
    pub(super) fn enqueue_manual(&self) -> SuspendFuture<TerminalSuspension> {
        let mut state = self.0.borrow_mut();
        if state.closed {
            return SuspendFuture::ready(Ok(TerminalSuspension::noop()));
        }
        if state.is_blocking_new_request() {
            return SuspendFuture::ready(Err(io::Error::other(NESTED_SUSPEND_ERROR)));
        }
        let slot = Completion::new();
        let ok_slot = slot.clone();
        let fail_slot = slot.clone();
        let queue = self.clone();
        state.requests.push_back(PendingRequest::Manual {
            accept: Box::new(move |interactive, id| {
                let handle = if interactive {
                    TerminalSuspension::live(queue, id)
                } else {
                    TerminalSuspension::noop()
                };
                Completion::resolve(&ok_slot, Ok(handle));
            }),
            fail: Box::new(move |error| Completion::resolve(&fail_slot, Err(error))),
        });
        SuspendFuture::managed(slot)
    }

    pub(super) fn request_manual_resume(&self, id: u64) -> SuspendFuture<()> {
        let mut state = self.0.borrow_mut();
        if state.closed || !state.suspended || state.active_manual != Some(id) {
            return SuspendFuture::ready(Ok(()));
        }
        state.active_manual = None;
        let slot = Completion::new();
        let ok_slot = slot.clone();
        state.pending_resume = Some(PendingResume {
            finish: Some(Box::new(move |result| {
                Completion::resolve(&ok_slot, result)
            })),
        });
        SuspendFuture::managed(slot)
    }

    pub(super) fn request_manual_drop_resume(&self, id: u64) {
        let mut state = self.0.borrow_mut();
        if state.closed || !state.suspended || state.active_manual != Some(id) {
            return;
        }
        state.active_manual = None;
        state.pending_resume = Some(PendingResume { finish: None });
    }
}

impl Host {
    pub(super) fn activate_manual(&self) -> u64 {
        let mut state = self.0.0.borrow_mut();
        state.next_manual_id = state.next_manual_id.wrapping_add(1).max(1);
        let id = state.next_manual_id;
        state.active_manual = Some(id);
        id
    }

    pub(in crate::runtime) fn has_pending_resume(&self) -> bool {
        self.0.0.borrow().pending_resume.is_some()
    }

    pub(super) fn take_pending_resume(&self) -> Option<PendingResume> {
        self.0.0.borrow_mut().pending_resume.take()
    }
}

impl App {
    /// Temporarily yield terminal ownership and return a [`TerminalSuspension`] handle
    /// that restores terminal modes and forces a full repaint on [`TerminalSuspension::resume`]
    /// or when dropped.
    // [spec:dtui:req:ink.runtime.resume]
    pub fn suspend_terminal_manual(self) -> SuspendFuture<TerminalSuspension> {
        match self.requests.try_peek() {
            Ok(requests) => requests.suspend.enqueue_manual(),
            Err(_) => SuspendFuture::ready(Ok(TerminalSuspension::noop())),
        }
    }
}

impl<W: Write> Renderer<W> {
    // [spec:dtui:req:ink.runtime.resume]
    pub(in crate::runtime) fn finish_manual_resume(&mut self) -> io::Result<()> {
        let Some(mut pending) = self.suspend.take_pending_resume() else {
            return Ok(());
        };
        let finish: ResolveFn = pending.finish.take().unwrap_or_else(|| Box::new(|_| {}));
        self.complete_interactive_resume(finish)?;
        if !self.exit.is_started() && !self.is_suspended() {
            self.dom.render_immediate(&mut self.tree);
            crate::input::finish_commit(&self.dom);
        }
        Ok(())
    }
}
