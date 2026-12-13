use super::{Renderer, cleanup::SignalGuard};
use dioxus_core::prelude::ReadableExt;
use std::{
    future::Future,
    io::{self, Write},
    sync::Arc,
    task::{Context, Wake, Waker},
    thread::{self, Thread},
    time::{Duration, Instant},
};

const SIGNAL_POLL_INTERVAL: Duration = Duration::from_millis(25);

struct ThreadWaker(Thread);

impl Wake for ThreadWaker {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.0.unpark();
    }
}

impl<W: Write> Renderer<W> {
    pub(super) fn poll_dom_with(&mut self, waker: &Waker) -> bool {
        std::pin::pin!(self.dom.wait_for_work())
            .poll(&mut Context::from_waker(waker))
            .is_ready()
    }

    pub(super) fn next_host_timeout(
        &self,
        start: Instant,
        last: Instant,
        period: Duration,
    ) -> Duration {
        let mut timeout = if self.has_pending_flush() || self.has_pending_suspend() {
            Duration::ZERO
        } else {
            self.frames.wait(period.saturating_sub(last.elapsed()))
        };
        if let Some(next) = self.next_animation_tick() {
            timeout = timeout.min(next.saturating_sub(start.elapsed()));
        }
        if let Some(next) = self.next_kitty_timeout() {
            timeout = timeout.min(next.saturating_sub(start.elapsed()));
        }
        if self.has_pending_concurrent_work() {
            timeout = Duration::ZERO;
        }
        timeout.min(SIGNAL_POLL_INTERVAL)
    }

    // [spec:dtui:req:ink.host.pipe]
    pub(super) fn drive_non_interactive(
        &mut self,
        signals: &SignalGuard,
        start: Instant,
        last: &mut Instant,
        period: Duration,
    ) -> io::Result<()> {
        let waker = Waker::from(Arc::new(ThreadWaker(thread::current())));
        while !self.exited() && signals.pending().is_none() {
            let dom_ready = self.poll_dom_with(&waker);
            if self.exited() || signals.pending().is_some() {
                break;
            }
            let has_concurrent = self.has_pending_concurrent_work();
            let pending_logs = self
                .app
                .requests
                .try_peek()
                .is_ok_and(|requests| !requests.logs.borrow().is_empty());
            let has_runnable = dom_ready
                || has_concurrent
                || self.frames.pending
                || self.has_pending_flush()
                || pending_logs;
            if !has_runnable && !self.has_async_work() {
                break;
            }
            let elapsed = start.elapsed();
            let due = dom_ready
                || pending_logs
                || self.frames.due()
                || self.flush.has_waiters()
                || self
                    .next_animation_tick()
                    .is_some_and(|next| next <= elapsed)
                || self
                    .next_kitty_timeout()
                    .is_some_and(|next| next <= elapsed);
            if due {
                *last = Instant::now();
                self.tick(elapsed)?;
                continue;
            }
            if has_concurrent {
                self.step_concurrent()?;
                continue;
            }
            if self.output.flush_pending {
                self.output.try_flush()?;
                if self.output.flush_pending {
                    thread::park_timeout(SIGNAL_POLL_INTERVAL);
                }
                continue;
            }
            let timeout = self.next_host_timeout(start, *last, period);
            if !timeout.is_zero() {
                thread::park_timeout(timeout);
            } else if last.elapsed() >= period {
                *last = Instant::now();
                self.tick(start.elapsed())?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use std::{
        cell::RefCell,
        future::poll_fn,
        rc::Rc,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
        },
        task::Poll,
    };

    #[derive(Clone, Default)]
    struct ChunkWriter {
        chunks: Rc<RefCell<Vec<String>>>,
    }

    impl Write for ChunkWriter {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            if !data.is_empty() {
                self.chunks
                    .borrow_mut()
                    .push(String::from_utf8_lossy(data).into_owned());
            }
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn sleep_async(delay: Duration) -> impl Future<Output = ()> + 'static {
        let ready = Arc::new(AtomicBool::new(false));
        let slot: Arc<Mutex<Option<Waker>>> = Arc::new(Mutex::new(None));
        let started = Arc::new(AtomicBool::new(false));
        poll_fn(move |cx| {
            if ready.load(Ordering::Acquire) {
                return Poll::Ready(());
            }
            *slot.lock().unwrap() = Some(cx.waker().clone());
            if !started.swap(true, Ordering::AcqRel) {
                let ready = ready.clone();
                let slot = slot.clone();
                thread::spawn(move || {
                    thread::sleep(delay);
                    ready.store(true, Ordering::Release);
                    if let Some(waker) = slot.lock().unwrap().take() {
                        waker.wake();
                    }
                });
            }
            Poll::Pending
        })
    }

    fn pipe_options() -> Options {
        Options {
            interactive: false,
            stdout_is_tty: false,
            screen_reader: false,
            alternate_screen: true,
            columns: 40,
            rows: 4,
            max_fps: 1000,
            ..Options::default()
        }
        .with_kitty_keyboard(KittyKeyboardOptions::enabled())
    }

    fn drive_pipe_with(
        dom: VirtualDom,
        writer: ChunkWriter,
        options: Options,
    ) -> (Vec<String>, Vec<String>, i32) {
        let signals = SignalGuard::install();
        let period = options.frame_period();
        let mut renderer = Renderer::mount_with_streams(
            dom,
            writer.clone(),
            InputStream::from(io::empty()),
            io::sink(),
            options,
        )
        .unwrap();
        let start = Instant::now();
        let mut last = start;
        renderer
            .drive_non_interactive(&signals, start, &mut last, period)
            .unwrap();
        let before_exit = writer.chunks.borrow().clone();
        let code = renderer.unmount().unwrap();
        (before_exit, writer.chunks.take(), code)
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Case {
        Async,
        ExplicitExit,
        Idle,
        Empty,
        StaticOnly,
    }

    #[derive(Clone, PartialEq)]
    struct SceneProps {
        case: Case,
        observed: Rc<RefCell<Vec<usize>>>,
        chunks: Rc<RefCell<Vec<String>>>,
    }

    #[component]
    fn PipeScene(props: SceneProps) -> Element {
        let app = use_app();
        let case = props.case;
        let mut items = use_signal(move || match case {
            Case::Async => vec!["b0"],
            Case::ExplicitExit => vec!["e0"],
            Case::StaticOnly => vec!["s0", "s1"],
            Case::Idle | Case::Empty => Vec::new(),
        });
        let mut status = use_signal(move || match case {
            Case::Async => "step-0",
            Case::ExplicitExit => "frame=0",
            Case::Idle | Case::Empty | Case::StaticOnly => "",
        });
        let _keep_alive = use_animation(
            Duration::from_millis(50),
            matches!(case, Case::ExplicitExit),
        );
        let (_, transition) = use_transition();
        use_cursor((!matches!(case, Case::Empty)).then_some((2, 0)));
        use_paste(matches!(case, Case::Async), |_| {});
        use_input(matches!(case, Case::Async), |_| {});
        let observed = props.observed.clone();
        let chunks = props.chunks.clone();
        use_hook(move || {
            if matches!(case, Case::Async | Case::ExplicitExit) {
                transition.start_async(async move {
                    sleep_async(Duration::from_millis(15)).await;
                    observed.borrow_mut().push(chunks.borrow().len());
                    items.write().push(if matches!(case, Case::ExplicitExit) {
                        "e1"
                    } else {
                        "b1"
                    });
                    status.set(if matches!(case, Case::ExplicitExit) {
                        "frame=1"
                    } else {
                        "step-1"
                    });
                    sleep_async(Duration::from_millis(15)).await;
                    observed.borrow_mut().push(chunks.borrow().len());
                    if matches!(case, Case::ExplicitExit) {
                        status.set("frame=2");
                        app.exit(Ok(7));
                    } else {
                        items.write().push("b2");
                        status.set("done");
                    }
                });
            }
        });
        match case {
            Case::Empty => rsx! {},
            Case::Idle => rsx! {
                column {
                    for row in 0..5 {
                        text { key: "{row}", "row-{row}" }
                    }
                }
            },
            Case::StaticOnly => {
                use_static_items(&items.read(), |item, _| rsx! { text { "{item}" } })
            }
            Case::Async | Case::ExplicitExit => rsx! {
                column {
                    {use_static_items(&items.read(), |item, _| rsx! { text { "{item}" } })}
                    text { "{status}" }
                }
            },
        }
    }

    // [spec:dtui:req:ink.host.pipe/test]
    #[test]
    fn pipe_commits_batches_and_final_live_view() -> Result<(), String> {
        struct Trace {
            case: Case,
            observed: Vec<usize>,
            before_exit: Vec<String>,
            chunks: Vec<String>,
            code: i32,
        }

        fn capture(case: Case) -> Trace {
            let writer = ChunkWriter::default();
            let observed = Rc::new(RefCell::new(Vec::new()));
            let (before_exit, chunks, code) = drive_pipe_with(
                VirtualDom::new_with_props(
                    PipeScene,
                    SceneProps {
                        case,
                        observed: observed.clone(),
                        chunks: writer.chunks.clone(),
                    },
                ),
                writer,
                pipe_options(),
            );
            Trace {
                case,
                observed: observed.take(),
                before_exit,
                chunks,
                code,
            }
        }

        fn check(
            Trace {
                case,
                observed,
                before_exit,
                chunks,
                code,
            }: Trace,
        ) -> Result<(), String> {
            let (exp_code, exp_before, exp_chunks, exp_observed): (
                i32,
                &[&str],
                &[&str],
                &[usize],
            ) = match case {
                Case::Async => (
                    0,
                    &["b0\n", "b1\n", "b2\n"],
                    &["b0\n", "b1\n", "b2\n", "done\n"],
                    &[1, 2],
                ),
                Case::ExplicitExit => (
                    7,
                    &["e0\n", "e1\n"],
                    &["e0\n", "e1\n", "frame=2\n"],
                    &[1, 2],
                ),
                Case::Idle => (0, &[], &["row-0\nrow-1\nrow-2\nrow-3\nrow-4\n"], &[]),
                Case::Empty => (0, &[], &["\n"], &[]),
                Case::StaticOnly => (0, &["s0\ns1\n"], &["s0\ns1\n", "\n"], &[]),
            };
            if code != exp_code
                || observed != exp_observed
                || before_exit != exp_before
                || chunks != exp_chunks
            {
                return Err(format!(
                    "pipe case mismatch: code={code} observed={observed:?} before={before_exit:?} chunks={chunks:?}"
                ));
            }
            let joined = chunks.concat();
            if joined.contains('\x1b') || joined.contains('\r') {
                return Err(format!("control sequence leaked into pipe: {joined:?}"));
            }
            Ok(())
        }

        for case in [
            Case::Async,
            Case::ExplicitExit,
            Case::Idle,
            Case::Empty,
            Case::StaticOnly,
        ] {
            check(capture(case))?;
        }
        Ok(())
    }

    #[test]
    fn pipe_waits_for_suspended_boundary_before_exit() {
        #[component]
        fn Pending() -> Element {
            let mut ready = use_signal(|| false);
            if !ready() {
                suspend(spawn(async move {
                    sleep_async(Duration::from_millis(15)).await;
                    ready.set(true);
                }))?;
            }
            rsx! { text { "resolved" } }
        }

        fn app() -> Element {
            rsx! {
                SuspenseBoundary {
                    fallback: |_| rsx! { text { "loading" } },
                    Pending {}
                }
            }
        }

        let (_, chunks, code) =
            drive_pipe_with(VirtualDom::new(app), ChunkWriter::default(), pipe_options());
        assert_eq!(code, 0);
        assert_eq!(chunks, ["resolved\n"]);
    }
}
