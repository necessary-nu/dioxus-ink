mod manual;
mod recovery;
#[cfg(test)]
mod recovery_tests;
#[cfg(test)]
mod resume_tests;
#[cfg(test)]
mod tests;

pub use manual::TerminalSuspension;
use recovery::{DoneGuard, PanicPayload, panic_io_error};

use super::{App, Renderer, Update};
use dioxus_core::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    future::Future,
    io::{self, Write},
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

pub(super) const NESTED_SUSPEND_ERROR: &str =
    "The terminal is already suspended. Resume the current suspension before suspending again.";

type BoxFuture = Pin<Box<dyn Future<Output = ()>>>;
type FinishFn = Box<dyn FnOnce()>;
type ResolveFn = Box<dyn FnOnce(io::Result<()>)>;
type PanicSlot = Rc<RefCell<Option<PanicPayload>>>;
type AsyncStartFn = Box<dyn FnOnce(Rc<Cell<bool>>) -> (BoxFuture, ResolveFn, PanicSlot)>;

struct Completion<T> {
    result: Option<io::Result<T>>,
    waker: Option<Waker>,
}

impl<T> Completion<T> {
    fn new() -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self {
            result: None,
            waker: None,
        }))
    }

    fn resolve(slot: &Rc<RefCell<Self>>, result: io::Result<T>) {
        let waker = {
            let mut state = slot.borrow_mut();
            if state.result.is_some() {
                return;
            }
            state.result = Some(result);
            state.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

enum FutureState<T> {
    Ready(Option<io::Result<T>>),
    DetachedAsync(Pin<Box<dyn Future<Output = T>>>),
    Managed(Rc<RefCell<Completion<T>>>),
    Done,
}

/// Future resolved after a component terminal suspension finishes, restores modes and repaints.
// [spec:dtui:req:ink.runtime.suspend]
pub struct SuspendFuture<T> {
    state: FutureState<T>,
}

impl<T> SuspendFuture<T> {
    fn ready(result: io::Result<T>) -> Self {
        Self {
            state: FutureState::Ready(Some(result)),
        }
    }

    fn managed(slot: Rc<RefCell<Completion<T>>>) -> Self {
        Self {
            state: FutureState::Managed(slot),
        }
    }
}

impl<T: Unpin> Unpin for SuspendFuture<T> {}

impl<T> Future for SuspendFuture<T> {
    type Output = io::Result<T>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = unsafe { self.get_unchecked_mut() };
        match &mut this.state {
            FutureState::Ready(result) => {
                let output = result.take().expect("SuspendFuture ready value missing");
                this.state = FutureState::Done;
                Poll::Ready(output)
            }
            FutureState::DetachedAsync(future) => match future.as_mut().poll(cx) {
                Poll::Ready(value) => {
                    this.state = FutureState::Done;
                    Poll::Ready(Ok(value))
                }
                Poll::Pending => Poll::Pending,
            },
            FutureState::Managed(slot) => {
                let mut state = slot.borrow_mut();
                if let Some(result) = state.result.take() {
                    drop(state);
                    this.state = FutureState::Done;
                    Poll::Ready(result)
                } else {
                    state.waker = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
            FutureState::Done => panic!("SuspendFuture polled after completion"),
        }
    }
}

enum PendingRequest {
    Sync {
        run: Box<dyn FnOnce() -> ResolveFn>,
        fail: Box<dyn FnOnce(io::Error)>,
    },
    Async {
        start: AsyncStartFn,
        fail: Box<dyn FnOnce(io::Error)>,
    },
    Manual {
        accept: Box<dyn FnOnce(bool, u64)>,
        fail: Box<dyn FnOnce(io::Error)>,
    },
}

impl PendingRequest {
    fn fail(self, error: io::Error) {
        match self {
            Self::Sync { fail, .. } | Self::Async { fail, .. } | Self::Manual { fail, .. } => {
                fail(error)
            }
        }
    }
}

struct PendingResume {
    finish: Option<ResolveFn>,
}

struct ActiveCallback {
    done: Rc<Cell<bool>>,
    finish: Option<ResolveFn>,
    panic: PanicSlot,
    interactive: bool,
}

struct State {
    closed: bool,
    suspended: bool,
    next_manual_id: u64,
    active_manual: Option<u64>,
    pending_resume: Option<PendingResume>,
    requests: VecDeque<PendingRequest>,
    active: Option<ActiveCallback>,
    pending_completions: Vec<FinishFn>,
}

impl State {
    fn is_blocking_new_request(&self) -> bool {
        self.suspended && self.pending_resume.is_none()
    }
}

#[derive(Clone)]
pub(super) struct Queue(Rc<RefCell<State>>);

impl Default for Queue {
    fn default() -> Self {
        Self::detached()
    }
}

impl Queue {
    fn detached() -> Self {
        Self(Rc::new(RefCell::new(State {
            closed: true,
            suspended: false,
            next_manual_id: 0,
            active_manual: None,
            pending_resume: None,
            requests: VecDeque::new(),
            active: None,
            pending_completions: Vec::new(),
        })))
    }

    fn live() -> Self {
        Self(Rc::new(RefCell::new(State {
            closed: false,
            suspended: false,
            next_manual_id: 0,
            active_manual: None,
            pending_resume: None,
            requests: VecDeque::new(),
            active: None,
            pending_completions: Vec::new(),
        })))
    }

    pub(super) fn is_suspended(&self) -> bool {
        self.0.borrow().suspended
    }

    fn enqueue_sync<T: 'static>(&self, action: impl FnOnce() -> T + 'static) -> SuspendFuture<T> {
        let mut state = self.0.borrow_mut();
        if state.closed {
            drop(state);
            return SuspendFuture::ready(Ok(action()));
        }
        if state.is_blocking_new_request() {
            return SuspendFuture::ready(Err(io::Error::other(NESTED_SUSPEND_ERROR)));
        }
        let slot = Completion::new();
        let ok_slot = slot.clone();
        let fail_slot = slot.clone();
        state.requests.push_back(PendingRequest::Sync {
            run: Box::new(move || {
                let value = action();
                Box::new(move |resume| {
                    let outcome = resume.map(|()| value);
                    Completion::resolve(&ok_slot, outcome);
                })
            }),
            fail: Box::new(move |error| Completion::resolve(&fail_slot, Err(error))),
        });
        SuspendFuture::managed(slot)
    }

    fn enqueue_async<F, T>(&self, action: impl FnOnce() -> F + 'static) -> SuspendFuture<T>
    where
        F: Future<Output = T> + 'static,
        T: 'static,
    {
        let mut state = self.0.borrow_mut();
        if state.closed {
            drop(state);
            return SuspendFuture {
                state: FutureState::DetachedAsync(Box::pin(action())),
            };
        }
        if state.is_blocking_new_request() {
            return SuspendFuture::ready(Err(io::Error::other(NESTED_SUSPEND_ERROR)));
        }
        let slot = Completion::new();
        let ok_slot = slot.clone();
        let fail_slot = slot.clone();
        let value_cell: Rc<RefCell<Option<T>>> = Rc::new(RefCell::new(None));
        state.requests.push_back(PendingRequest::Async {
            start: Box::new(move |done_flag| {
                let future = action();
                let store = value_cell.clone();
                let panic_slot: PanicSlot = Rc::new(RefCell::new(None));
                let panic_store = panic_slot.clone();
                let driver = Box::pin(async move {
                    let _done = DoneGuard(done_flag);
                    let mut future = Box::pin(future);
                    let outcome = std::future::poll_fn(|cx| {
                        match catch_unwind(AssertUnwindSafe(|| future.as_mut().poll(cx))) {
                            Ok(Poll::Pending) => Poll::Pending,
                            Ok(Poll::Ready(value)) => Poll::Ready(Ok(value)),
                            Err(payload) => Poll::Ready(Err(payload)),
                        }
                    })
                    .await;
                    match outcome {
                        Ok(value) => *store.borrow_mut() = Some(value),
                        Err(payload) => *panic_store.borrow_mut() = Some(payload),
                    }
                });
                let finish: ResolveFn = Box::new(move |resume| {
                    let outcome = match resume {
                        Err(error) => Err(error),
                        Ok(()) => value_cell.borrow_mut().take().ok_or_else(|| {
                            io::Error::new(io::ErrorKind::Interrupted, "suspension cancelled")
                        }),
                    };
                    Completion::resolve(&ok_slot, outcome);
                });
                (driver, finish, panic_slot)
            }),
            fail: Box::new(move |error| Completion::resolve(&fail_slot, Err(error))),
        });
        SuspendFuture::managed(slot)
    }
}

pub(super) struct Host(Queue);

impl Host {
    pub(super) fn new() -> Self {
        Self(Queue::live())
    }

    pub(super) fn queue(&self) -> Queue {
        self.0.clone()
    }

    pub(super) fn is_suspended(&self) -> bool {
        self.0.is_suspended()
    }

    fn set_suspended(&self, suspended: bool) {
        self.0.0.borrow_mut().suspended = suspended;
    }

    pub(super) fn has_pending_requests(&self) -> bool {
        !self.0.0.borrow().requests.is_empty()
    }

    fn pop_request(&self) -> Option<PendingRequest> {
        self.0.0.borrow_mut().requests.pop_front()
    }

    pub(super) fn has_active_callback(&self) -> bool {
        self.0.0.borrow().active.is_some()
    }

    pub(super) fn is_callback_done(&self) -> bool {
        self.0
            .0
            .borrow()
            .active
            .as_ref()
            .is_some_and(|active| active.done.get())
    }

    fn set_active_callback(&self, active: ActiveCallback) {
        self.0.0.borrow_mut().active = Some(active);
    }

    fn take_active_callback(&self) -> Option<ActiveCallback> {
        self.0.0.borrow_mut().active.take()
    }

    fn push_pending_completion(&self, finish: FinishFn) {
        self.0.0.borrow_mut().pending_completions.push(finish);
    }

    pub(super) fn take_pending_completions(&self) -> Vec<FinishFn> {
        std::mem::take(&mut self.0.0.borrow_mut().pending_completions)
    }

    pub(super) fn has_pending_completions(&self) -> bool {
        !self.0.0.borrow().pending_completions.is_empty()
    }

    pub(super) fn is_busy(&self) -> bool {
        let state = self.0.0.borrow();
        state.suspended
            || state.active.is_some()
            || state.active_manual.is_some()
            || state.pending_resume.is_some()
            || !state.requests.is_empty()
            || !state.pending_completions.is_empty()
    }

    pub(super) fn close(&self) {
        let (requests, active, pending_resume, completions) = {
            let mut state = self.0.0.borrow_mut();
            state.closed = true;
            state.suspended = false;
            state.active_manual = None;
            (
                std::mem::take(&mut state.requests),
                state.active.take(),
                state.pending_resume.take(),
                std::mem::take(&mut state.pending_completions),
            )
        };
        for request in requests {
            request.fail(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "session unmounted before suspension started",
            ));
        }
        if let Some(mut active) = active
            && let Some(finish) = active.finish.take()
        {
            finish(Ok(()));
        }
        if let Some(mut pending) = pending_resume
            && let Some(finish) = pending.finish.take()
        {
            finish(Ok(()));
        }
        for finish in completions {
            finish();
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.close();
    }
}

impl App {
    /// Temporarily yield terminal ownership to run a synchronous callback, then restore
    /// terminal modes and force a full repaint.
    // [spec:dtui:req:ink.runtime.suspend]
    pub fn suspend_terminal<T: 'static>(
        self,
        action: impl FnOnce() -> T + 'static,
    ) -> SuspendFuture<T> {
        match self.requests.try_peek() {
            Ok(requests) => requests.suspend.enqueue_sync(action),
            Err(_) => SuspendFuture::ready(Ok(action())),
        }
    }

    /// Temporarily yield terminal ownership to run an asynchronous callback, then restore
    /// terminal modes and force a full repaint once the future completes.
    // [spec:dtui:req:ink.runtime.suspend]
    pub fn suspend_terminal_async<F, T>(
        self,
        action: impl FnOnce() -> F + 'static,
    ) -> SuspendFuture<T>
    where
        F: Future<Output = T> + 'static,
        T: 'static,
    {
        match self.requests.try_peek() {
            Ok(requests) => requests.suspend.enqueue_async(action),
            Err(_) => SuspendFuture {
                state: FutureState::DetachedAsync(Box::pin(action())),
            },
        }
    }
}

impl<W: Write> Renderer<W> {
    pub fn is_suspended(&self) -> bool {
        self.suspend.is_suspended()
    }

    pub(super) fn has_pending_suspend(&self) -> bool {
        self.suspend.has_pending_requests()
            || self.suspend.is_callback_done()
            || self.suspend.has_pending_resume()
            || self.suspend.has_pending_completions()
    }

    // [spec:dtui:req:ink.runtime.suspend]
    // [spec:dtui:req:ink.runtime.recovery]
    pub fn suspend<T>(&mut self, action: impl FnOnce() -> T) -> io::Result<T> {
        self.input_decoder.reset();
        let interactive = self.begin_suspend()?;
        let outcome = catch_unwind(AssertUnwindSafe(action));
        let resumed = if interactive {
            self.end_suspend_recovered().into_io_result()
        } else {
            self.render()
        };
        match outcome {
            Ok(value) => {
                resumed?;
                Ok(value)
            }
            Err(payload) => resume_unwind(payload),
        }
    }

    /// Yield terminal ownership for interactive sessions. Returns `Ok(true)` when terminal
    /// modes were released, or `Ok(false)` when non-interactive mode skipped the handoff.
    // [spec:dtui:req:ink.runtime.suspend]
    // [spec:dtui:req:ink.runtime.recovery]
    pub(super) fn begin_suspend(&mut self) -> io::Result<bool> {
        if !self.output.options.interactive {
            if !self.exit.is_started()
                && (!self.app.requests.peek().logs.borrow().is_empty() || self.frames.pending)
            {
                self.deliver_and_draw(Update::Flush, false, true)?;
            }
            return Ok(false);
        }
        if self.is_suspended() {
            return Err(io::Error::other(NESTED_SUSPEND_ERROR));
        }
        if !self.exit.is_started()
            && (!self.app.requests.peek().logs.borrow().is_empty() || self.frames.pending)
        {
            self.deliver_and_draw(Update::Flush, false, true)?;
        }
        self.output.cancel_kitty_probe();
        self.suspend.set_suspended(true);
        self.console.set_suspended(true);
        if self.exit.is_started() {
            return Ok(true);
        }
        self.frames.pending = false;
        self.input_decoder.reset();
        if let Err(error) = self.output.suspend() {
            self.recover_failed_begin(false);
            return Err(error);
        }
        if let Err(error) = self.stdin.pause() {
            self.recover_failed_begin(true);
            return Err(error);
        }
        Ok(true)
    }

    fn complete_interactive_resume(&mut self, finish: ResolveFn) -> io::Result<()> {
        let report = self.end_suspend_recovered();
        if let Some(error) = report.input_error {
            finish(Err(error));
            self.dom.process_events();
            return Ok(());
        }
        if !self.output.options.interactive || self.exit.is_started() {
            finish(Ok(()));
            return Ok(());
        }
        match self.output.flush() {
            Ok(()) => {
                finish(Ok(()));
                self.dom.process_events();
                Ok(())
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                self.suspend
                    .push_pending_completion(Box::new(move || finish(Ok(()))));
                Ok(())
            }
            Err(_) => {
                finish(Ok(()));
                self.dom.process_events();
                Ok(())
            }
        }
    }

    pub(super) fn finish_async_suspend(&mut self) -> io::Result<()> {
        let Some(mut active) = self.suspend.take_active_callback() else {
            return Ok(());
        };
        let Some(finish) = active.finish.take() else {
            return Ok(());
        };
        if let Some(payload) = active.panic.borrow_mut().take() {
            if active.interactive {
                let _ = self.end_suspend_recovered();
            }
            finish(Err(panic_io_error(&payload)));
            self.dom.process_events();
            resume_unwind(payload);
        }
        if active.interactive {
            self.complete_interactive_resume(finish)?;
        } else {
            finish(Ok(()));
            self.dom.process_events();
        }
        if !self.exit.is_started() && !self.is_suspended() {
            self.dom.render_immediate(&mut self.tree);
            crate::input::finish_commit(&self.dom);
        }
        Ok(())
    }

    pub(super) fn drain_suspend_requests(&mut self) -> io::Result<()> {
        while !self.exit.is_started()
            && !self.is_suspended()
            && !self.suspend.has_active_callback()
            && !self.suspend.has_pending_completions()
            && let Some(request) = self.suspend.pop_request()
        {
            match request {
                PendingRequest::Sync { run, fail } => {
                    let interactive = match self.begin_suspend() {
                        Ok(value) => value,
                        Err(error) => {
                            self.fail_request_and_reconcile(fail, error);
                            continue;
                        }
                    };
                    if interactive {
                        self.fail_queued_as_nested();
                    }
                    match catch_unwind(AssertUnwindSafe(run)) {
                        Ok(finish) => {
                            if interactive {
                                self.complete_interactive_resume(finish)?;
                            } else {
                                finish(Ok(()));
                                self.dom.process_events();
                            }
                            if !self.exit.is_started() && !self.is_suspended() {
                                self.dom.render_immediate(&mut self.tree);
                                crate::input::finish_commit(&self.dom);
                            }
                        }
                        Err(payload) => {
                            if interactive {
                                let _ = self.end_suspend_recovered();
                            }
                            fail(panic_io_error(&payload));
                            self.dom.process_events();
                            resume_unwind(payload);
                        }
                    }
                }
                PendingRequest::Async { start, fail } => {
                    let interactive = match self.begin_suspend() {
                        Ok(value) => value,
                        Err(error) => {
                            self.fail_request_and_reconcile(fail, error);
                            continue;
                        }
                    };
                    if interactive {
                        self.fail_queued_as_nested();
                    }
                    let done = Rc::new(Cell::new(false));
                    let flag = done.clone();
                    let started = catch_unwind(AssertUnwindSafe(|| {
                        self.dom.in_scope(ScopeId::ROOT, || {
                            let (driver, finish, panic) = start(flag);
                            spawn(driver);
                            (finish, panic)
                        })
                    }));
                    let (finish, panic) = match started {
                        Ok(parts) => parts,
                        Err(payload) => {
                            if interactive {
                                let _ = self.end_suspend_recovered();
                            }
                            fail(panic_io_error(&payload));
                            self.dom.process_events();
                            resume_unwind(payload);
                        }
                    };
                    self.suspend.set_active_callback(ActiveCallback {
                        done,
                        finish: Some(finish),
                        panic,
                        interactive,
                    });
                    self.dom.process_events();
                    self.dom.render_immediate(&mut self.tree);
                    crate::input::finish_commit(&self.dom);
                    if self.is_suspended() {
                        self.app.requests.peek().logs.borrow_mut().clear();
                    }
                    if self.suspend.is_callback_done() {
                        self.finish_async_suspend()?;
                    } else if self.is_suspended() {
                        self.fail_queued_as_nested();
                        break;
                    }
                }
                PendingRequest::Manual { accept, fail } => {
                    let interactive = match self.begin_suspend() {
                        Ok(value) => value,
                        Err(error) => {
                            self.fail_request_and_reconcile(fail, error);
                            continue;
                        }
                    };
                    let id = if interactive {
                        let id = self.suspend.activate_manual();
                        self.fail_queued_as_nested();
                        id
                    } else {
                        0
                    };
                    accept(interactive, id);
                    self.dom.process_events();
                    self.dom.render_immediate(&mut self.tree);
                    crate::input::finish_commit(&self.dom);
                    if self.is_suspended() {
                        self.app.requests.peek().logs.borrow_mut().clear();
                    }
                    if self.suspend.has_pending_resume() {
                        self.finish_manual_resume()?;
                    } else if self.is_suspended() {
                        self.fail_queued_as_nested();
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    fn fail_queued_as_nested(&self) {
        while let Some(nested) = self.suspend.pop_request() {
            nested.fail(io::Error::other(NESTED_SUSPEND_ERROR));
        }
    }

    pub(super) fn release_suspend_completions(&mut self) {
        let completions = self.suspend.take_pending_completions();
        if !completions.is_empty() {
            for finish in completions {
                finish();
            }
            self.dom.process_events();
        }
    }
}
