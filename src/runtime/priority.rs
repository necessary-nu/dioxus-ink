use std::cell::Cell;

thread_local! {
    static CURRENT_PRIORITY: Cell<Option<EventPriority>> = const { Cell::new(None) };
}

// [spec:dtui:req:ink.input.priority]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum EventPriority {
    Deferred,
    #[default]
    Default,
    Discrete,
}

pub(crate) struct PriorityGuard {
    previous: Option<EventPriority>,
}

impl Drop for PriorityGuard {
    fn drop(&mut self) {
        CURRENT_PRIORITY.with(|slot| slot.set(self.previous));
    }
}

pub(crate) fn enter(priority: EventPriority) -> PriorityGuard {
    let previous = CURRENT_PRIORITY.with(|slot| slot.replace(Some(priority)));
    PriorityGuard { previous }
}

/// Resolves the active event priority, defaulting to `EventPriority::Default` when idle.
// [spec:dtui:req:ink.input.priority]
pub fn current_update_priority() -> EventPriority {
    CURRENT_PRIORITY
        .with(Cell::get)
        .unwrap_or(EventPriority::Default)
}

/// Runs `update` at discrete event priority and restores the prior priority on return or unwind.
// [spec:dtui:req:ink.input.priority]
pub fn discrete_updates<R>(update: impl FnOnce() -> R) -> R {
    let _guard = enter(EventPriority::Discrete);
    update()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{input::dispatch_input, prelude::*};
    use std::{
        cell::RefCell,
        collections::VecDeque,
        io::{self, Read, Write},
        panic::{AssertUnwindSafe, catch_unwind},
        rc::Rc,
        task::{Poll, Waker},
    };

    #[derive(Clone, Default)]
    struct Gate(Rc<RefCell<GateState>>);

    #[derive(Default)]
    struct GateState {
        ready: bool,
        wakers: Vec<Waker>,
    }

    impl Gate {
        fn resolve(&self) {
            let wakers = {
                let mut state = self.0.borrow_mut();
                state.ready = true;
                std::mem::take(&mut state.wakers)
            };
            for waker in wakers {
                waker.wake();
            }
        }

        async fn wait(&self) {
            std::future::poll_fn(|cx| {
                let mut state = self.0.borrow_mut();
                if state.ready {
                    Poll::Ready(())
                } else {
                    state.wakers.push(cx.waker().clone());
                    Poll::Pending
                }
            })
            .await
        }
    }

    #[derive(Clone, Default)]
    struct ChunkPipe(Rc<RefCell<VecDeque<Vec<u8>>>>);

    impl ChunkPipe {
        fn push(&self, chunk: &str) {
            self.0.borrow_mut().push_back(chunk.as_bytes().to_vec());
        }
    }

    impl Read for ChunkPipe {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let mut queue = self.0.borrow_mut();
            let Some(front) = queue.front_mut() else {
                return Err(io::ErrorKind::WouldBlock.into());
            };
            let count = front.len().min(buf.len());
            buf[..count].copy_from_slice(&front[..count]);
            front.drain(..count);
            if front.is_empty() {
                queue.pop_front();
            }
            Ok(count)
        }
    }

    #[derive(Clone, Default)]
    struct Log(Rc<RefCell<Vec<String>>>);

    impl Log {
        fn push(&self, entry: impl Into<String>) {
            self.0.borrow_mut().push(entry.into());
        }

        fn take(&self) -> Vec<String> {
            self.0.take()
        }
    }

    struct TraceWriter(Log);

    impl Write for TraceWriter {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.0.push(format!(
                "echo:{}",
                String::from_utf8_lossy(data).replace('\n', "|")
            ));
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[component]
    fn SuspendedPane(active: bool) -> Element {
        let gate = consume_context::<Gate>();
        let mut ready = use_signal(|| false);
        if active && !ready() {
            suspend(spawn(async move {
                gate.wait().await;
                ready.set(true);
            }))?;
        }
        let label = if active { "pane:ready" } else { "pane:idle" };
        rsx! { text { "{label}" } }
    }

    #[component]
    fn ChildListener() -> Element {
        let log = consume_context::<Log>();
        use_input_with_text(true, move |text, key| {
            let label = match key.code {
                KeyCode::Up => "UP",
                _ => text,
            };
            log.push(format!("cb:child:{label}:{:?}", current_update_priority()));
        });
        rsx! {}
    }

    fn priority_scene() -> Element {
        let log = consume_context::<Log>();
        let mut typed = use_signal(String::new);
        let mut tab = use_signal(|| "home");
        let mut show_pane = use_signal(|| false);
        let (pending, transition) = use_transition();
        let deferred = use_deferred_value(typed(), None);
        let cb_log = log.clone();
        use_input_with_text(true, move |text, key| {
            let label = match key.code {
                KeyCode::Up => "UP",
                _ => text,
            };
            cb_log.push(format!("cb:parent:{label}:{:?}", current_update_priority()));
            match key.code {
                KeyCode::Char('S') => show_pane.set(true),
                KeyCode::Char('M') => {
                    typed.write().push('m');
                    let tr_log = cb_log.clone();
                    transition.start(move || {
                        tr_log.push(format!("tr:{:?}", current_update_priority()));
                        tab.set("summary");
                    });
                }
                KeyCode::Up => typed.write().push_str("UP"),
                _ => typed.write().push_str(text),
            }
        });
        let paste_log = log.clone();
        use_paste(true, move |text| {
            paste_log.push(format!("paste:{text}:{:?}", current_update_priority()));
        });
        rsx! {
            column {
                ChildListener {}
                text { "in={typed} def={deferred} pend={pending} tab={tab}" }
                SuspenseBoundary {
                    fallback: |_| rsx! { text { "pane:loading" } },
                    SuspendedPane { active: show_pane() }
                }
            }
        }
    }

    // [spec:dtui:req:ink.input.priority/test]
    #[test]
    fn keyboard_updates_retain_discrete_priority() -> Result<(), String> {
        struct Run {
            concurrent: bool,
            key_while_suspended: Vec<String>,
            chunk_while_suspended: Vec<String>,
            mixed_transition: Vec<String>,
            nested_deferred: Vec<String>,
            resolved: Vec<String>,
        }

        fn drive(concurrent: bool) -> Run {
            let log = Log::default();
            let pipe = ChunkPipe::default();
            let gate = Gate::default();
            let dom = VirtualDom::new(priority_scene);
            dom.provide_root_context(log.clone());
            dom.provide_root_context(gate.clone());
            let render_log = log.clone();
            let config = Options {
                columns: 60,
                rows: 10,
                interactive: true,
                debug: true,
                concurrent,
                ..Options::default()
            }
            .with_on_render(move |_| render_log.push("render"));
            let mut renderer = Renderer::mount_with_streams(
                dom,
                TraceWriter(log.clone()),
                InputStream::from(pipe.clone()),
                io::sink(),
                config,
            )
            .unwrap();
            renderer.flush_concurrent().unwrap();
            log.take();

            renderer
                .input(Input::Key(Key::press(KeyCode::Char('S'))))
                .unwrap();
            renderer.flush_concurrent().unwrap();
            log.take();

            renderer
                .input(Input::Key(Key::press(KeyCode::Char('a'))))
                .unwrap();
            renderer.flush_concurrent().unwrap();
            let key_while_suspended = log.take();

            pipe.push("b\x1b[Ac");
            assert!(renderer.read_input().unwrap());
            renderer.flush_concurrent().unwrap();
            let chunk_while_suspended = log.take();

            renderer
                .input(Input::Key(Key::press(KeyCode::Char('M'))))
                .unwrap();
            renderer.flush_concurrent().unwrap();
            let mixed_transition = log.take();

            {
                let _deferred = enter(EventPriority::Deferred);
                assert_eq!(current_update_priority(), EventPriority::Deferred);
                renderer
                    .input(Input::Key(Key::press(KeyCode::Char('z'))))
                    .unwrap();
                assert_eq!(current_update_priority(), EventPriority::Deferred);
            }
            renderer.flush_concurrent().unwrap();
            let nested_deferred = log.take();

            gate.resolve();
            renderer.flush_concurrent().unwrap();
            let resolved = log.take();

            renderer.unmount().unwrap();
            Run {
                concurrent,
                key_while_suspended,
                chunk_while_suspended,
                mixed_transition,
                nested_deferred,
                resolved,
            }
        }

        fn verify(
            Run {
                concurrent,
                key_while_suspended,
                chunk_while_suspended,
                mixed_transition,
                nested_deferred,
                resolved,
            }: Run,
        ) -> Result<(), String> {
            let tag = if concurrent { "concurrent" } else { "sync" };
            let want_key = [
                "cb:child:a:Discrete",
                "cb:parent:a:Discrete",
                "echo:in=a def= pend=false tab=home|pane:loading",
                "render",
                "echo:in=a def=a pend=false tab=home|pane:loading",
                "render",
            ];
            if key_while_suspended != want_key {
                return Err(format!("{tag} key: {key_while_suspended:?}"));
            }
            let want_chunk = [
                "cb:child:b:Discrete",
                "cb:parent:b:Discrete",
                "cb:child:UP:Discrete",
                "cb:parent:UP:Discrete",
                "cb:child:c:Discrete",
                "cb:parent:c:Discrete",
                "echo:in=abUPc def=a pend=false tab=home|pane:loading",
                "render",
                "echo:in=abUPc def=abUPc pend=false tab=home|pane:loading",
                "render",
            ];
            if chunk_while_suspended != want_chunk {
                return Err(format!("{tag} chunk: {chunk_while_suspended:?}"));
            }
            let want_mixed = [
                "cb:child:M:Discrete",
                "cb:parent:M:Discrete",
                "echo:in=abUPcm def=abUPc pend=true tab=home|pane:loading",
                "render",
                "tr:Deferred",
                "echo:in=abUPcm def=abUPcm pend=false tab=summary|pane:loading",
                "render",
            ];
            if mixed_transition != want_mixed {
                return Err(format!("{tag} mixed: {mixed_transition:?}"));
            }
            let want_nested = [
                "cb:child:z:Discrete",
                "cb:parent:z:Discrete",
                "echo:in=abUPcmz def=abUPcm pend=false tab=summary|pane:loading",
                "render",
                "echo:in=abUPcmz def=abUPcmz pend=false tab=summary|pane:loading",
                "render",
            ];
            if nested_deferred != want_nested {
                return Err(format!("{tag} nested: {nested_deferred:?}"));
            }
            let want_resolved = [
                "echo:in=abUPcmz def=abUPcmz pend=false tab=summary|pane:ready",
                "render",
            ];
            if resolved != want_resolved {
                return Err(format!("{tag} resolved: {resolved:?}"));
            }
            Ok(())
        }

        assert!(EventPriority::Deferred < EventPriority::Default);
        assert!(EventPriority::Default < EventPriority::Discrete);
        assert_eq!(current_update_priority(), EventPriority::Default);

        for concurrent in [false, true] {
            verify(drive(concurrent))?;
        }
        Ok(())
    }

    #[test]
    fn direct_dispatch_and_panics_restore_prior_priority() {
        fn bare() -> Element {
            let log = consume_context::<Log>();
            let key_log = log.clone();
            use_input(true, move |_| {
                key_log.push(format!("key:{:?}", current_update_priority()));
            });
            use_paste(true, move |_| {
                log.push(format!("paste:{:?}", current_update_priority()));
            });
            rsx! {}
        }

        let log = Log::default();
        let mut dom = VirtualDom::new(bare);
        dom.provide_root_context(log.clone());
        let mut tree = TerminalTree::default();
        dom.rebuild(&mut tree);

        {
            let _deferred = enter(EventPriority::Deferred);
            dispatch_input(&mut dom, Input::Key(Key::press(KeyCode::Char('k'))));
            dispatch_input(&mut dom, Input::Paste("hi".into()));
            assert_eq!(current_update_priority(), EventPriority::Deferred);

            let panicked = catch_unwind(AssertUnwindSafe(|| {
                discrete_updates(|| {
                    assert_eq!(current_update_priority(), EventPriority::Discrete);
                    panic!("unwind");
                });
            }));
            assert!(panicked.is_err());
            assert_eq!(current_update_priority(), EventPriority::Deferred);
        }
        assert_eq!(current_update_priority(), EventPriority::Default);
        assert_eq!(log.take(), ["key:Discrete", "paste:Discrete"]);
    }
}
