use super::{Renderer, Update};
use dioxus_core::prelude::ReadableExt;
use std::{
    any::Any,
    cell::Cell,
    io::{self, Write},
    rc::Rc,
};

pub(super) type PanicPayload = Box<dyn Any + Send + 'static>;

pub(super) struct ResumeReport {
    pub(super) input_error: Option<io::Error>,
    pub(super) output_error: Option<io::Error>,
}

impl ResumeReport {
    pub(super) fn ok() -> Self {
        Self {
            input_error: None,
            output_error: None,
        }
    }

    pub(super) fn into_io_result(self) -> io::Result<()> {
        match self.input_error.or(self.output_error) {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

pub(super) struct DoneGuard(pub(super) Rc<Cell<bool>>);

impl Drop for DoneGuard {
    fn drop(&mut self) {
        self.0.set(true);
    }
}

pub(super) fn panic_io_error(payload: &PanicPayload) -> io::Error {
    if let Some(message) = payload.downcast_ref::<&str>() {
        io::Error::other(*message)
    } else if let Some(message) = payload.downcast_ref::<String>() {
        io::Error::other(message.clone())
    } else {
        io::Error::other("suspension callback panicked")
    }
}

impl<W: Write> Renderer<W> {
    // [spec:dtui:req:ink.runtime.recovery]
    pub(super) fn recover_failed_begin(&mut self, recover_stdin: bool) {
        self.suspend.set_suspended(false);
        self.console.set_suspended(false);
        if recover_stdin {
            let _ = self.stdin.resume();
        }
        let _ = self.output.resume();
        let _ = self.output.set_paste(crate::input::paste_active(&self.dom));
        let _ = self.output.set_mouse(crate::input::mouse_active(&self.dom));
    }

    // [spec:dtui:req:ink.runtime.recovery]
    pub(super) fn end_suspend_recovered(&mut self) -> ResumeReport {
        if !self.is_suspended() {
            return ResumeReport::ok();
        }
        if !self.exit.is_started() {
            // Reconcile state updates made during suspension while still silenced so
            // ref-counted input/paste owners are current before modes are restored.
            self.dom.render_immediate(&mut self.tree);
            crate::input::finish_commit(&self.dom);
            self.app.requests.peek().logs.borrow_mut().clear();
        }
        self.suspend.set_suspended(false);
        self.console.set_suspended(false);
        if !self.output.options.interactive || self.exit.is_started() {
            return ResumeReport::ok();
        }
        let mut report = ResumeReport::ok();
        if let Err(error) = self.stdin.resume() {
            report.input_error = Some(error);
        }
        if let Err(error) = self.output.resume() {
            report.output_error.get_or_insert(error);
        }
        if let Err(error) = self.output.set_paste(crate::input::paste_active(&self.dom)) {
            report.output_error.get_or_insert(error);
        }
        if let Err(error) = self.output.set_mouse(crate::input::mouse_active(&self.dom)) {
            report.output_error.get_or_insert(error);
        }
        match self.handle_root_error() {
            Ok(true) => return report,
            Ok(false) => {}
            Err(error) => {
                report.output_error.get_or_insert(error);
            }
        }
        if let Err(error) = self.draw_after_resume(Update::Flush, self.output.options.debug) {
            report.output_error.get_or_insert(error);
        }
        report
    }

    // [spec:dtui:req:ink.runtime.recovery]
    pub(super) fn fail_request_and_reconcile(
        &mut self,
        fail: Box<dyn FnOnce(io::Error)>,
        error: io::Error,
    ) {
        fail(error);
        self.dom.process_events();
        if !self.exit.is_started() && !self.is_suspended() {
            self.dom.render_immediate(&mut self.tree);
            crate::input::finish_commit(&self.dom);
        }
    }
}
