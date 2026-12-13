use super::{ExitResult, Renderer, writers};
use crate::{prelude::html, style::TerminalAttributes};
use dioxus_core::{dioxus_vdom::CapturedError, prelude::*};
use std::{
    backtrace::BacktraceStatus,
    fmt, fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
};

// [spec:dtui:req:ink.runtime.errors]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StackFrame {
    Parsed {
        function: String,
        file: String,
        line: usize,
        column: usize,
    },
    Raw(String),
}

impl StackFrame {
    pub fn parsed(
        function: impl Into<String>,
        file: impl Into<String>,
        line: usize,
        column: usize,
    ) -> Self {
        Self::Parsed {
            function: function.into(),
            file: file.into(),
            line,
            column,
        }
    }
}

/// Implements [`std::error::Error`] so `?` propagates structured context into [`ErrorBoundary`] handlers.
// [spec:dtui:req:ink.runtime.errors]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorReport {
    pub message: String,
    pub component_stack: Vec<String>,
    pub frames: Vec<StackFrame>,
}

impl ErrorReport {
    /// Capture the caller's source location and active Dioxus component stack.
    #[track_caller]
    pub fn new(message: impl Into<String>) -> Self {
        let location = std::panic::Location::caller();
        let component_stack = capture_component_stack();
        let function = component_stack.first().cloned().unwrap_or_default();
        Self {
            message: message.into(),
            component_stack,
            frames: vec![StackFrame::Parsed {
                function,
                file: location.file().to_owned(),
                line: location.line() as usize,
                column: location.column() as usize,
            }],
        }
    }

    pub fn bare(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            component_stack: capture_component_stack(),
            frames: Vec::new(),
        }
    }

    /// Parse a stack trace (V8/Ink or Rust backtrace format) alongside the message.
    pub fn from_stack(message: impl Into<String>, stack: &str) -> Self {
        let message = message.into();
        let frames = parse_stack_trace(&message, stack);
        let mut component_stack = capture_component_stack();
        if component_stack.is_empty() {
            component_stack = frames
                .iter()
                .filter_map(|frame| match frame {
                    StackFrame::Parsed { function, .. } if !function.is_empty() => {
                        Some(function.clone())
                    }
                    _ => None,
                })
                .collect();
        }
        Self {
            message,
            component_stack,
            frames,
        }
    }

    /// Downcasts [`ErrorReport`] when attached, otherwise parses the error's Rust backtrace.
    pub fn from_captured(error: &CapturedError) -> Self {
        if let Some(report) = error.downcast_ref::<Self>() {
            return report.clone();
        }
        let message = error.to_string();
        let backtrace = error.backtrace();
        let frames = if backtrace.status() == BacktraceStatus::Captured {
            parse_rust_backtrace(&backtrace.to_string())
        } else {
            Vec::new()
        };
        Self {
            message,
            component_stack: Vec::new(),
            frames,
        }
    }

    pub fn with_component(mut self, name: impl Into<String>) -> Self {
        let name = name.into();
        if self.component_stack.first() != Some(&name) {
            self.component_stack.insert(0, name.clone());
        }
        if let Some(StackFrame::Parsed { function, .. }) = self.frames.first_mut()
            && function.is_empty()
        {
            *function = name;
        }
        self
    }

    pub fn with_frame(mut self, frame: StackFrame) -> Self {
        self.frames.push(frame);
        self
    }

    pub fn with_frames(mut self, frames: impl IntoIterator<Item = StackFrame>) -> Self {
        self.frames.extend(frames);
        self
    }

    pub fn origin(&self) -> Option<(&str, usize, usize)> {
        match self.frames.first()? {
            StackFrame::Parsed {
                file, line, column, ..
            } if !file.is_empty() && *line > 0 => Some((file.as_str(), *line, *column)),
            _ => None,
        }
    }

    pub fn to_io_error(&self) -> io::Error {
        io::Error::other(self.message.clone())
    }
}

impl fmt::Display for ErrorReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ErrorReport {}

fn exit_error_from_captured(captured: &CapturedError, report: &ErrorReport) -> io::Error {
    if let Some(io_err) = captured.downcast_ref::<io::Error>() {
        return io::Error::new(io_err.kind(), io_err.to_string());
    }
    report.to_io_error()
}

fn capture_component_stack() -> Vec<String> {
    let Some(runtime) = dioxus_core::dioxus_vdom::Runtime::try_current() else {
        return Vec::new();
    };
    let Some(mut scope) = runtime.try_current_scope_id() else {
        return Vec::new();
    };
    let mut stack = Vec::new();
    loop {
        if let Some(name) = scope_name(scope)
            && !matches!(
                name.as_str(),
                "app" | "SuspenseBoundary" | "ErrorBoundary" | "root"
            )
        {
            stack.push(name);
        }
        match runtime.parent_scope(scope) {
            Some(parent) if parent != ScopeId::ROOT => scope = parent,
            _ => break,
        }
    }
    stack
}

fn scope_name(scope: ScopeId) -> Option<String> {
    let formatted = format!("{scope:?}");
    let (_, quoted) = formatted.split_once(", \"")?;
    let name = quoted.strip_suffix("\")")?;
    let short = name.rsplit("::").next().unwrap_or(name);
    (!short.is_empty()).then(|| short.to_owned())
}

fn parse_stack_trace(message: &str, stack: &str) -> Vec<StackFrame> {
    let lines: Vec<&str> = stack
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    if lines.is_empty() {
        return Vec::new();
    }
    let first_msg = message.split('\n').next().unwrap_or("");
    let skip = if lines[0].starts_with("Error:")
        || lines[0] == "Error"
        || (!first_msg.is_empty() && lines[0].ends_with(first_msg))
    {
        message.split('\n').count()
    } else {
        0
    };
    let body = &lines[skip.min(lines.len())..];
    if body
        .iter()
        .any(|line| parse_rust_frame_header(line).is_some())
    {
        return parse_rust_backtrace(&body.join("\n"));
    }
    body.iter().map(|line| parse_js_stack_line(line)).collect()
}

fn parse_js_stack_line(line: &str) -> StackFrame {
    let trimmed = line.trim();
    let Some(rest) = trimmed.strip_prefix("at ") else {
        return StackFrame::Raw(line.to_owned());
    };
    let (function, location) = if let Some(open) = rest.rfind(" (")
        && let Some(inner) = rest[open + 2..].strip_suffix(')')
    {
        (rest[..open].trim().to_owned(), inner)
    } else {
        (String::new(), rest.trim())
    };
    if let Some((file, line_num, col_num)) = parse_location(location) {
        StackFrame::Parsed {
            function,
            file: file.to_owned(),
            line: line_num,
            column: col_num,
        }
    } else {
        StackFrame::Raw(line.to_owned())
    }
}

fn parse_rust_frame_header(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    let (index, rest) = trimmed.split_once(':')?;
    if index.is_empty() || !index.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(rest.trim())
}

fn parse_rust_backtrace(backtrace: &str) -> Vec<StackFrame> {
    let lines: Vec<&str> = backtrace
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    let mut frames = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let Some(function) = parse_rust_frame_header(lines[i]) else {
            i += 1;
            continue;
        };
        let mut parsed = None;
        if let Some(next) = lines.get(i + 1)
            && let Some(loc) = next.trim().strip_prefix("at ")
        {
            i += 1;
            if let Some((file, line_num, col_num)) = parse_location(loc.trim()) {
                parsed = Some(StackFrame::Parsed {
                    function: function.to_owned(),
                    file: file.to_owned(),
                    line: line_num,
                    column: col_num,
                });
            }
        }
        frames.push(parsed.unwrap_or_else(|| StackFrame::Raw(lines[i].to_owned())));
        i += 1;
    }
    frames
}

fn parse_location(location: &str) -> Option<(&str, usize, usize)> {
    let (before_col, col_str) = location.rsplit_once(':')?;
    let col: usize = col_str.parse().ok()?;
    let (file, line_str) = before_col.rsplit_once(':')?;
    let line: usize = line_str.parse().ok()?;
    if file.is_empty() || line == 0 || col == 0 {
        return None;
    }
    Some((file, line, col))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn file_url_to_path(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix("file://")?;
    let path = rest.strip_prefix("localhost").unwrap_or(rest);
    Some(PathBuf::from(percent_decode(path)))
}

fn relative_path(base: &Path, target: &Path) -> PathBuf {
    let base_parts: Vec<Component<'_>> = base.components().collect();
    let target_parts: Vec<Component<'_>> = target.components().collect();
    let common = base_parts
        .iter()
        .zip(&target_parts)
        .take_while(|(a, b)| a == b)
        .count();
    let mut relative = PathBuf::new();
    for _ in common..base_parts.len() {
        relative.push("..");
    }
    for part in &target_parts[common..] {
        relative.push(part.as_os_str());
    }
    relative
}

fn cleanup_path(raw: &str) -> String {
    let cwd = std::env::current_dir().ok();
    if let Some(path) = file_url_to_path(raw) {
        if let Some(cwd) = cwd.as_deref() {
            return relative_path(cwd, &path).to_string_lossy().into_owned();
        }
        return path.to_string_lossy().into_owned();
    }
    let path = Path::new(raw);
    if path.is_absolute()
        && let Some(cwd) = cwd.as_deref()
        && let Ok(stripped) = path.strip_prefix(cwd)
    {
        return stripped.to_string_lossy().into_owned();
    }
    raw.strip_prefix("./").unwrap_or(raw).to_owned()
}

fn leading_tabs_to_spaces(line: &str) -> String {
    let tabs = line.bytes().take_while(|&b| b == b'\t').count();
    if tabs == 0 {
        return line.to_owned();
    }
    let mut out = String::with_capacity(tabs * 2 + line.len() - tabs);
    for _ in 0..tabs {
        out.push_str("  ");
    }
    out.push_str(&line[tabs..]);
    out
}

fn read_code_excerpt(file: &str, line: usize, around: usize) -> Option<Vec<(usize, String)>> {
    if file.is_empty() || line == 0 {
        return None;
    }
    let fs_path = file_url_to_path(file).unwrap_or_else(|| PathBuf::from(file));
    let source = fs::read_to_string(&fs_path)
        .or_else(|_| fs::read_to_string(cleanup_path(file)))
        .ok()?;
    let lines: Vec<&str> = source
        .split('\n')
        .map(|entry| entry.strip_suffix('\r').unwrap_or(entry))
        .collect();
    if line > lines.len() {
        return None;
    }
    let min_line = line.saturating_sub(around).max(1);
    let max_line = line.saturating_add(around).min(lines.len());
    Some(
        (min_line..=max_line)
            .map(|num| (num, leading_tabs_to_spaces(lines[num - 1])))
            .collect(),
    )
}

// [spec:dtui:req:ink.runtime.errors]
#[component]
pub fn ErrorOverview(report: ErrorReport) -> Element {
    let origin = report
        .origin()
        .map(|(file, line, column)| (cleanup_path(file), file.to_owned(), line, column))
        .filter(|(display, _, _, _)| !display.is_empty());
    let excerpt = origin
        .as_ref()
        .and_then(|(_, raw_file, line, _)| read_code_excerpt(raw_file, *line, 3));
    let line_width = excerpt
        .as_ref()
        .and_then(|entries| entries.iter().map(|(num, _)| num.to_string().len()).max())
        .unwrap_or(0);

    rsx! {
        column {
            padding: 1,
            row {
                text { background_color: "red", color: "white", " ERROR " }
                text { " {report.message}" }
            }
            if let Some((display_path, _, line, column)) = &origin {
                row {
                    margin_top: 1,
                    text { dim_color: true, "{display_path}:{line}:{column}" }
                }
            }
            if let Some(entries) = &excerpt {
                column {
                    margin_top: 1,
                    for (num, value) in entries {
                        {
                            let is_error = origin.as_ref().is_some_and(|(_, _, line, _)| *line == *num);
                            let label = if is_error {
                                format!("Line {num}, error")
                            } else {
                                format!("Line {num}")
                            };
                            let gutter = format!("{num:>line_width$}:");
                            let content = format!(" {value}");
                            rsx! {
                                row {
                                    key: "{num}",
                                    row {
                                        width: (line_width + 1) as i64,
                                        if is_error {
                                            text {
                                                background_color: "red",
                                                color: "white",
                                                aria_label: "{label}",
                                                "{gutter}"
                                            }
                                        } else {
                                            text {
                                                dim_color: true,
                                                aria_label: "{label}",
                                                "{gutter}"
                                            }
                                        }
                                    }
                                    if is_error {
                                        text {
                                            background_color: "red",
                                            color: "white",
                                            "{content}"
                                        }
                                    } else {
                                        text { "{content}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if !report.frames.is_empty() {
                column {
                    margin_top: 1,
                    for (index, frame) in report.frames.iter().enumerate() {
                        match frame {
                            StackFrame::Parsed {
                                function,
                                file,
                                line,
                                column,
                            } if !file.is_empty() && *line > 0 && *column > 0 => {
                                let cleaned = cleanup_path(file);
                                let aria = format!("at {cleaned} line {line} column {column}");
                                let loc = format!(" ({cleaned}:{line}:{column})");
                                rsx! {
                                    row {
                                        key: "{index}",
                                        text { dim_color: true, "- " }
                                        text { dim_color: true, bold: true, "{function}" }
                                        text {
                                            dim_color: true,
                                            color: "gray",
                                            aria_label: "{aria}",
                                            "{loc}"
                                        }
                                    }
                                }
                            }
                            StackFrame::Raw(raw) => {
                                let formatted = format!("{raw}\\t ");
                                rsx! {
                                    row {
                                        key: "{index}",
                                        text { dim_color: true, "- " }
                                        text { dim_color: true, bold: true, "{formatted}" }
                                    }
                                }
                            }
                            StackFrame::Parsed {
                                function,
                                file,
                                line,
                                column,
                            } => {
                                let formatted = format!("{function} ({file}:{line}:{column})\\t ");
                                rsx! {
                                    row {
                                        key: "{index}",
                                        text { dim_color: true, "- " }
                                        text { dim_color: true, bold: true, "{formatted}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

impl<W: Write> Renderer<W> {
    fn root_error(&self) -> Option<CapturedError> {
        self.dom
            .runtime()
            .has_context::<ErrorContext>(ScopeId::ROOT_ERROR_BOUNDARY)?
            .error()
    }

    // [spec:dtui:req:ink.runtime.errors]
    pub(super) fn handle_root_error(&mut self) -> io::Result<bool> {
        if self.exit.is_started() {
            return Ok(false);
        }
        let Some(captured) = self.root_error() else {
            return Ok(false);
        };
        let report = ErrorReport::from_captured(&captured);
        let exit_error = exit_error_from_captured(&captured, &report);

        self.stdin.settle()?;
        self.output.set_paste(false)?;

        let mut error_tree = crate::tree::TerminalTree::default();
        let mut error_dom =
            VirtualDom::new_with_props(ErrorOverview, ErrorOverviewProps { report });
        error_dom.rebuild(&mut error_tree);
        self.tree = error_tree;
        self.frame = self.output.draw(&self.tree, None)?;
        self.frames.pending = false;
        self.tree.take_dirty();

        // Debug mode emits a second snapshot during unmount teardown, matching Ink.
        if self.output.options.debug {
            self.frame = self.output.draw(&self.tree, None)?;
        }

        let logs = self.app.requests.peek().logs.clone();
        {
            let mut requests = self.app.requests.write();
            requests.exit_locked = true;
            requests.exit = None;
        }
        self.exit.begin_flushing(ExitResult::Error(exit_error));
        drop(std::mem::replace(
            &mut self.dom,
            VirtualDom::new(|| VNode::empty()),
        ));
        writers::Delivery::Cleanup.send(&mut self.output, &mut self.stderr, logs.take())?;
        self.stdin.close()?;
        self.registration.take();
        self.output.prepare_shutdown();
        self.try_finish_shutdown()?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use std::{
        cell::{Cell, RefCell},
        future::Future,
        pin::Pin,
        rc::Rc,
        task::{Context, Poll, Waker},
    };

    #[derive(Clone, Default)]
    struct HoldWriter {
        bytes: Rc<RefCell<Vec<u8>>>,
        hold: Rc<Cell<bool>>,
        pending: Rc<Cell<bool>>,
        events: Rc<RefCell<Vec<String>>>,
    }

    impl Write for HoldWriter {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.bytes.borrow_mut().extend_from_slice(data);
            if !data.is_empty() && self.hold.get() {
                self.pending.set(true);
            }
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            if self.pending.get() {
                if self.hold.get() {
                    return Err(io::ErrorKind::WouldBlock.into());
                }
                self.pending.set(false);
                self.events.borrow_mut().push("flushed".into());
            }
            Ok(())
        }
    }

    #[component]
    fn FailingLeaf(fail: bool, log: Rc<RefCell<Vec<String>>>) -> Element {
        use_drop(move || log.borrow_mut().push("leaf-drop".into()));
        if fail {
            let report = ErrorReport::new("leaf exploded");
            return Err(report.into());
        }
        rsx! { text { "leaf-ok" } }
    }

    #[component]
    fn ParentBox(fail: bool, log: Rc<RefCell<Vec<String>>>) -> Element {
        use_drop({
            let log = log.clone();
            move || log.borrow_mut().push("parent-drop".into())
        });
        rsx! { FailingLeaf { fail, log } }
    }

    // [spec:dtui:req:ink.runtime.errors/test]
    #[test]
    fn caught_and_uncaught_errors_settle_after_cleanup() -> Result<(), String> {
        #[derive(Clone, PartialEq)]
        struct SceneProps {
            caught: bool,
            fail_on_mount: bool,
            log: Rc<RefCell<Vec<String>>>,
        }

        #[component]
        fn Scene(props: SceneProps) -> Element {
            let mut fail = use_signal(|| props.fail_on_mount);
            use_input(true, move |_| fail.set(true));
            let log = props.log.clone();
            if props.caught {
                rsx! {
                    ErrorBoundary {
                        handle_error: |errors: ErrorContext| {
                            let info = errors
                                .error()
                                .map(|err| {
                                    let report = ErrorReport::from_captured(&err);
                                    format!(
                                        "caught:{}|ctx:{}",
                                        report.message,
                                        report.component_stack.join(">")
                                    )
                                })
                                .unwrap_or_default();
                            rsx! { text { "{info}" } }
                        },
                        ParentBox { fail: fail(), log }
                    }
                }
            } else {
                rsx! { ParentBox { fail: fail(), log } }
            }
        }

        struct Outcome {
            caught: bool,
            debug: bool,
            interactive: bool,
            exited_after_trigger: bool,
            output: String,
            events: Vec<String>,
            exit_summary: String,
            settled_before_flush: bool,
        }

        fn exercise(caught: bool, debug: bool, interactive: bool, fail_on_mount: bool) -> Outcome {
            let log = Rc::new(RefCell::new(Vec::new()));
            let writer = HoldWriter {
                events: log.clone(),
                ..HoldWriter::default()
            };
            let options = Options {
                columns: 80,
                rows: 24,
                interactive,
                stdout_is_tty: interactive,
                debug,
                screen_reader: false,
                ..Options::default()
            };
            let dom = VirtualDom::new_with_props(
                Scene,
                SceneProps {
                    caught,
                    fail_on_mount,
                    log: log.clone(),
                },
            );
            if fail_on_mount && !caught {
                writer.hold.set(true);
            }
            let mut renderer = Renderer::mount(dom, writer.clone(), options).unwrap();
            let mut waiter = renderer.exit_waiter();
            if !fail_on_mount {
                if !caught {
                    writer.hold.set(true);
                }
                renderer
                    .input(Input::Key(Key::press(KeyCode::Char('x'))))
                    .unwrap();
            }
            let exited_after_trigger = renderer.exited();
            let settled_before_flush = !caught && waiter.is_settled();
            if !caught {
                assert_eq!(
                    renderer.wait_until_exit().unwrap_err().kind(),
                    io::ErrorKind::WouldBlock
                );
                writer.hold.set(false);
            }
            let exit_result = if caught {
                let code = renderer.unmount().unwrap();
                format!("ok:{code}")
            } else {
                let res = renderer.wait_until_exit().unwrap();
                let waiter_res =
                    match Pin::new(&mut waiter).poll(&mut Context::from_waker(Waker::noop())) {
                        Poll::Ready(ExitResult::Error(e)) => e.to_string(),
                        other => format!("{other:?}"),
                    };
                let unmount_err = renderer.unmount().unwrap_err().to_string();
                match res {
                    ExitResult::Error(e) => format!("err:{e}|{waiter_res}|{unmount_err}"),
                    other => format!("unexpected:{other:?}"),
                }
            };
            Outcome {
                caught,
                debug,
                interactive,
                exited_after_trigger,
                output: String::from_utf8(writer.bytes.borrow().clone()).unwrap(),
                events: log.borrow().clone(),
                exit_summary: exit_result,
                settled_before_flush,
            }
        }

        fn verify(
            Outcome {
                caught,
                debug,
                interactive,
                exited_after_trigger,
                output,
                events,
                exit_summary,
                settled_before_flush,
            }: Outcome,
        ) -> Result<(), String> {
            let tag = format!("caught={caught} debug={debug} interactive={interactive}");
            if caught {
                if exited_after_trigger {
                    return Err(format!("{tag}: caught error exited session"));
                }
                if !output.contains("caught:leaf exploded") || output.contains(" ERROR ") {
                    return Err(format!("{tag}: unexpected caught output {output:?}"));
                }
                if exit_summary != "ok:0" {
                    return Err(format!("{tag}: got {exit_summary}"));
                }
                return Ok(());
            }
            if !exited_after_trigger || settled_before_flush {
                return Err(format!(
                    "{tag}: exited={exited_after_trigger} settled_before_flush={settled_before_flush}"
                ));
            }
            let count = output.matches("ERROR").count();
            let expected_count = if debug { 2 } else { 1 };
            if count != expected_count {
                return Err(format!(
                    "{tag}: expected {expected_count} ERROR headers, got {count} in {output:?}"
                ));
            }
            if !output.contains("leaf exploded")
                || !output.contains("errors.rs:")
                || !output.contains("ErrorReport::new")
            {
                return Err(format!(
                    "{tag}: missing message/location/excerpt in {output:?}"
                ));
            }
            if exit_summary != "err:leaf exploded|leaf exploded|leaf exploded" {
                return Err(format!("{tag}: unexpected exit {exit_summary}"));
            }
            if events.last().map(String::as_str) != Some("flushed")
                || !events.iter().any(|e| e == "parent-drop")
            {
                return Err(format!("{tag}: cleanup did not precede flush {events:?}"));
            }
            if interactive && !output.ends_with("\x1b[?25h") {
                return Err(format!("{tag}: cursor was not restored"));
            }
            Ok(())
        }

        for caught in [false, true] {
            for debug in [false, true] {
                for interactive in [false, true] {
                    for fail_on_mount in [false, true] {
                        verify(exercise(caught, debug, interactive, fail_on_mount))?;
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn panics_and_anyhow_errors_fail_with_overview() {
        fn panicking() -> Element {
            panic!("boom panic")
        }

        fn bailing() -> Element {
            Err(CapturedError::msg("plain anyhow failure").into())
        }

        let mut panic_out = Vec::new();
        let renderer = Renderer::mount(
            VirtualDom::new(panicking),
            &mut panic_out,
            Options {
                interactive: false,
                screen_reader: false,
                ..Options::default()
            },
        )
        .unwrap();
        assert!(renderer.exited());
        let err = renderer.unmount().unwrap_err();
        let panic_text = String::from_utf8(panic_out).unwrap();
        assert!(panic_text.contains("ERROR"));
        assert!(err.to_string().contains("Encountered panic"));

        let mut bail_out = Vec::new();
        let renderer = Renderer::mount(
            VirtualDom::new(bailing),
            &mut bail_out,
            Options {
                interactive: false,
                screen_reader: false,
                ..Options::default()
            },
        )
        .unwrap();
        assert!(renderer.exited());
        let err = renderer.unmount().unwrap_err();
        assert_eq!(err.to_string(), "plain anyhow failure");
        let bail_text = String::from_utf8(bail_out).unwrap();
        assert!(bail_text.contains("ERROR"));
        assert!(bail_text.contains("plain anyhow failure"));
    }

    #[test]
    fn stack_parsers_preserve_locations_and_raw_lines() {
        let bt = "   0: my_app::Failing\n             at ./src/app.rs:12:5\n   1: unknown_frame\n";
        let frames = parse_rust_backtrace(bt);
        assert_eq!(
            frames,
            vec![
                StackFrame::parsed("my_app::Failing", "./src/app.rs", 12, 5),
                StackFrame::Raw("   1: unknown_frame".into()),
            ]
        );

        let js = "Error: bad\n    at native\n    at Boom (missing.js:7:3)";
        let report = ErrorReport::from_stack("bad", js);
        assert_eq!(report.origin(), None);
        assert_eq!(
            report.frames,
            vec![
                StackFrame::Raw("    at native".into()),
                StackFrame::parsed("Boom", "missing.js", 7, 3),
            ]
        );
    }
}
