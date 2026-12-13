use super::streams::Reader;
use crossterm::terminal;
use dioxus_core::prelude::*;
use std::{
    cell::{Cell, RefCell},
    io::{self, IsTerminal, Read},
    rc::Rc,
};

type Toggle = Box<dyn FnMut(bool) -> io::Result<()>>;
type Listener = Callback<Rc<[u8]>>;

struct Source {
    reader: RefCell<Reader>,
    listeners: RefCell<Vec<Listener>>,
    toggle: RefCell<Option<Toggle>>,
    raw_mode_supported: bool,
    tty: bool,
    headless: bool,
    requests: Cell<usize>,
    raw: Cell<bool>,
    closed: Cell<bool>,
    paused: Cell<bool>,
}

impl Source {
    fn new(reader: impl Read + 'static, toggle: Option<Toggle>, tty: bool) -> Self {
        let raw_mode_supported = toggle.is_some();
        Self {
            reader: RefCell::new(Reader::new(reader)),
            listeners: RefCell::default(),
            toggle: RefCell::new(toggle),
            raw_mode_supported,
            tty,
            headless: false,
            requests: Cell::new(0),
            raw: Cell::new(false),
            closed: Cell::new(false),
            paused: Cell::new(false),
        }
    }

    fn headless() -> Self {
        Self {
            headless: true,
            ..Self::new(io::empty(), None, false)
        }
    }

    fn set_raw(&self, enabled: bool) -> io::Result<()> {
        if !self.raw_mode_supported {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "raw mode is not supported on this input stream",
            ));
        }
        if enabled != self.raw.get() {
            let mut slot = self
                .toggle
                .try_borrow_mut()
                .map_err(|_| io::ErrorKind::WouldBlock)?;
            let Some(change) = slot.as_mut() else {
                return Err(io::ErrorKind::BrokenPipe.into());
            };
            change(enabled)?;
            self.raw.set(enabled);
        }
        Ok(())
    }

    fn notify(&self, bytes: &[u8]) {
        let callbacks = self.listeners.borrow().clone();
        if bytes.is_empty() || callbacks.is_empty() {
            return;
        }
        let bytes = Rc::<[u8]>::from(bytes);
        for callback in callbacks {
            callback.call(bytes.clone());
        }
    }
}

/// A reader supplied to [super::Renderer::mount_with_streams]. Plain [Read]
/// values have no raw mode. Hosts with a terminal can supply its mode setter.
pub struct InputStream(Rc<Source>);

impl<R: Read + 'static> From<R> for InputStream {
    fn from(reader: R) -> Self {
        Self(Rc::new(Source::new(reader, None, false)))
    }
}

impl InputStream {
    /// Wrap a terminal reader without raw-mode support.
    pub fn tty(reader: impl Read + 'static) -> Self {
        Self(Rc::new(Source::new(reader, None, true)))
    }

    /// The setter receives true on first acquisition and false after final release.
    pub fn with_raw_mode(
        reader: impl Read + 'static,
        setter: impl FnMut(bool) -> io::Result<()> + 'static,
    ) -> Self {
        Self(Rc::new(Source::new(reader, Some(Box::new(setter)), true)))
    }

    pub fn is_tty(&self) -> bool {
        self.0.tty
    }

    /// Use process stdin with terminal detection. Only restore raw mode
    /// if this stream enabled it.
    pub fn process() -> Self {
        let stdin = io::stdin();
        if !stdin.is_terminal() {
            return stdin.into();
        }
        let mut acquired = false;
        Self::with_raw_mode(stdin, move |enabled| {
            // The built-in event loop or an embedding host may already own the terminal.
            if enabled && !terminal::is_raw_mode_enabled()? {
                terminal::enable_raw_mode()?;
                acquired = true;
            } else if !enabled && acquired {
                terminal::disable_raw_mode()?;
                acquired = false;
            }
            Ok(())
        })
    }

    // [spec:dtui:req:ink.runtime.string]
    pub(super) fn headless() -> Self {
        Self(Rc::new(Source::headless()))
    }

    pub(super) fn install(self, dom: &VirtualDom) -> Self {
        self.reinstall(dom);
        self
    }

    pub(super) fn reinstall(&self, dom: &VirtualDom) {
        dom.provide_root_context(self.0.clone());
    }

    pub(super) fn next_chunk(&self) -> io::Result<Option<String>> {
        let mut reader = self.0.reader.borrow_mut();
        reader.next_chunk(|bytes| self.0.notify(bytes))
    }

    pub(super) fn is_active(&self) -> bool {
        self.0.requests.get() > 0 || !self.0.listeners.borrow().is_empty()
    }

    pub(super) fn settle(&self) -> io::Result<bool> {
        if self.0.paused.get() {
            return Ok(false);
        }
        // Defer the physical release until after reconciliation. A replacement
        // owner in the same commit can keep raw mode enabled.
        if self.0.requests.get() == 0 && self.0.raw.get() {
            self.0.set_raw(false)?;
            return Ok(true);
        }
        Ok(false)
    }

    // [spec:dtui:req:ink.runtime.recovery]
    pub(super) fn pause(&self) -> io::Result<()> {
        self.0.paused.set(true);
        if self.0.raw.get()
            && let Err(error) = self.0.set_raw(false)
        {
            // Force recovery to reassert raw mode in case the failed transition left terminal state uncertain.
            self.0.raw.set(false);
            return Err(error);
        }
        Ok(())
    }

    pub(super) fn resume(&self) -> io::Result<()> {
        self.0.paused.set(false);
        if self.0.requests.get() > 0 && !self.0.raw.get() {
            self.0.set_raw(true)?;
        }
        Ok(())
    }

    // [spec:dtui:req:ink.host.cleanup]
    pub(super) fn shutdown(&self) -> io::Result<()> {
        self.0.paused.set(false);
        self.0.closed.set(true);
        self.0.listeners.borrow_mut().clear();
        self.0.requests.set(0);
        if let Ok(mut reader) = self.0.reader.try_borrow_mut() {
            reader.release();
        }
        let result = if self.0.raw.get() {
            let res = self.0.set_raw(false);
            // Mark raw mode released even on error so Drop will not attempt a duplicate restore.
            self.0.raw.set(false);
            res
        } else {
            Ok(())
        };
        if let Ok(mut toggle) = self.0.toggle.try_borrow_mut() {
            *toggle = None;
        }
        result
    }
}

impl Drop for InputStream {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

/// A component's handle to the session reader. Reads consume the same buffered
/// bytes as [super::Renderer::read_input] and may block on the configured stream.
#[derive(Clone)]
pub struct Stdin {
    source: Rc<Source>,
    requests: Rc<Cell<Option<usize>>>,
}

fn use_source() -> Rc<Source> {
    use_root_context(|| Rc::new(Source::new(io::empty(), None, false)))
}

/// Each call owns its own balanced raw-mode requests. Removing the component
/// releases outstanding requests, including those made through cloned handles.
pub fn use_stdin() -> Stdin {
    let source = use_source();
    let requests = use_hook(|| Rc::new(Cell::new(Some(0))));
    let owner = Stdin { source, requests };
    let cleanup = owner.clone();
    use_drop(move || {
        let outstanding = cleanup.requests.take().unwrap_or_default();
        let total = &cleanup.source.requests;
        total.set(total.get() - outstanding);
    });
    owner
}

/// Observe bytes read through the shared stream without consuming another copy.
/// A host delivering decoded events through [super::Renderer::input] has no raw bytes.
pub fn use_stdin_data(mut callback: impl FnMut(&[u8]) + 'static) {
    let source = use_source();
    if source.headless {
        return;
    }
    let listener = use_callback(move |data: Rc<[u8]>| callback(&data));
    use_hook(|| source.listeners.borrow_mut().push(listener));
    use_drop(move || {
        source
            .listeners
            .borrow_mut()
            .retain(|&item| item != listener)
    });
}

impl Stdin {
    pub fn is_raw_mode_supported(&self) -> bool {
        self.source.raw_mode_supported
    }

    /// Enabling may return the host's error. Final restoration runs at the
    /// next renderer commit or unmount and reports errors to the host.
    // [spec:dtui:req:ink.hooks.raw]
    pub fn set_raw_mode(&self, enabled: bool) -> io::Result<()> {
        if self.source.headless {
            return Ok(());
        }
        if self.source.closed.get() {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        let count = self.requests.get().ok_or(io::ErrorKind::BrokenPipe)?;
        let total = &self.source.requests;
        if enabled {
            if !self.is_raw_mode_supported() {
                return self.source.set_raw(true);
            }
            if !self.source.paused.get() {
                self.source.set_raw(true)?;
            }
            total.set(total.get() + 1);
            self.requests.set(Some(count + 1));
        } else if !self.is_raw_mode_supported() {
            return self.source.set_raw(false);
        } else if count != 0 {
            total.set(total.get() - 1);
            self.requests.set(Some(count - 1));
        }
        Ok(())
    }
}

impl Read for Stdin {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.requests.get().is_none() || self.source.closed.get() {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        // A data listener may try to read again before its callback returns.
        let mut reader = self
            .source
            .reader
            .try_borrow_mut()
            .map_err(|_| io::ErrorKind::WouldBlock)?;
        let count = reader.read(buf)?;
        self.source.notify(&buf[..count]);
        Ok(count)
    }
}
