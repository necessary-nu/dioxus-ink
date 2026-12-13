# Rendering and lifecycle

[Inventory and key](README.md) · [Bundled cases](cases.md) · [Headless comparisons](observations.md)

Start at `render` for a mounted session or `renderToString` for a snapshot. A Dioxus app can give ownership of the event loop to `run` or drive `Renderer` directly. Check whether a feature is available inside a component, on the host, or both.

Rust sources include [runtime.rs](../../src/runtime.rs), [output.rs](../../src/output.rs), [layout.rs](../../src/layout.rs).

- [Mount and schedule](#mount-and-schedule)
- [Instance and application hooks](#instance-and-application-hooks)
- [Headless output](#headless-output)
- [Flush and teardown behavior](#flush-and-teardown-behavior)

## Mount and schedule

Ink 8.0.0 · [render.js](https://unpkg.com/ink@8.0.0/build/render.js) · [ink.js](https://unpkg.com/ink@8.0.0/build/ink.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `render` | Mount a tree and return controls for that session. | `Renderer::mount` returns a host handle. run owns the event loop. | Mapped | [inline](cases.md#inline), [tty](cases.md#tty) |
| `render.tree` | Accept a React node including fragments and component trees. | Pass a VirtualDom or a root component returning Element. | Mapped | [components](cases.md#components) |
| `render.options` | Options object or a writable stream in second position. | Pass a writer and Options to mount. `run_with_options` uses stdout. | Mapped | [streams](cases.md#streams) |
| `render.stdout` | Default to process stdout. Accept custom writable streams. | Generic Write at mount. | Mapped | [streams](cases.md#streams) |
| `render.stdin` | Default to process stdin. Accept custom readable streams. | `run` reads terminal events. `Renderer::mount_with_streams` accepts a reader for `read_input`, which handles UTF-8 text and ASCII control keys. Hosts can also supply decoded events. | Mapped | [initial-streams](cases.md#initial-streams), [tty](cases.md#tty) |
| `render.stderr` | Default to process stderr. Redirect from the first render. | `Renderer::mount_with_streams` routes startup diagnostics to the supplied writer. `set_stderr` redirects later writes. | Mapped | [initial-streams](cases.md#initial-streams), [streams](cases.md#streams) |
| `render.debug` | Off by default. Append snapshots without overwriting earlier ones. | `Options::debug` defaults to false. Each debug render writes a snapshot and fires the callback, including identical commits and the final render on unmount. | Mapped | [debug](cases.md#debug), [debug-updates](cases.md#debug-updates) |
| `render.exitOnCtrlC` | On by default. Opt out to handle Ctrl+C as input. | Options.`exit_on_ctrl_c`. Release events do not exit. | Mapped | [keys](cases.md#keys), [tty](cases.md#tty) |
| `render.patchConsole` | On by default outside debug mode. Route console methods around the UI and restore them before React cleanup. | `Options::patch_console` defaults to `true` and routes `console_*` / `ConsoleWriter` calls through live-aware stdout and stderr streams outside debug mode, restoring the prior sink before component teardown. | Mapped | [console](cases.md#console) |
| `render.onRender` | Call after a frame write. Does not wait for stream callbacks. | `Options::with_on_render` accepts a captured closure for every commit, including mount. It runs after the writer accepts the bytes and before flush. `Options.on_render` also accepts a function pointer. | Mapped | [render](cases.md#render) |
| `render.onRender.renderTime` | Report elapsed render time in milliseconds. | Callback receives Duration. The comparison checks ordering and finiteness only. | Mapped | [render](cases.md#render) |
| `render.isScreenReaderEnabled` | Override the environment switch for accessible output. | Options.`screen_reader` selects spoken output. | Mapped | [accessibility](cases.md#accessibility) |
| `render.maxFps` | Default 30. Limit visual commits when updates arrive faster. | `Options.max_fps` defaults to 30. Input and ticks share a deadline rounded up to whole milliseconds. Resizing reflows immediately without resetting the deadline. Debug and screen-reader output bypass the cap. | Mapped | [render](cases.md#render) |
| `render.incrementalRendering` | Off by default. Repaint changed lines and skip safe equal prefixes. | Options.incremental compares styled graphemes, restores active colors and preserves unchanged rows when the frame grows or shrinks. | Mapped | [inline](cases.md#inline), [incremental](cases.md#incremental) |
| `render.concurrent` | Off by default. Enable interruptible updates, transitions and deferred values. | `Options.concurrent` defaults to false and defers initial mount commits until `step_concurrent`, `flush_concurrent`, `tick`, or `render`. | Mapped | [concurrent](cases.md#concurrent) |
| `render.interactive` | Choose using stdout TTY and CI unless explicitly overridden. | `run` follows stdout TTY and CI. Custom hosts can use `Options::for_output` and override `interactive`. | Mapped | [host-mode](cases.md#host-mode), [tty](cases.md#tty), [static](cases.md#static) |
| `render.alternateScreen` | Off by default. Use a disposable buffer when interactive on a TTY. | `alternate_screen` requires both `interactive` and `stdout_is_tty`. The built-in host detects stdout even with forced interaction. | Mapped | [buffers](cases.md#buffers), [alternate](cases.md#alternate) |
| `render.kittyKeyboard` | Protocol negotiation is opt-in. Accept mode and flags. | `Options::with_kitty_keyboard` accepts `KittyKeyboardOptions` with mode and flags; omitting it opts out. See the input chapter. | Mapped | [kitty](cases.md#kitty), [kitty-mode](cases.md#kitty-mode) |
| `render.reuse` | Warn when a second mount targets the same live stdout and reuse its session. | `render` and `render_with_streams` register live sessions by `OutputKey`, write Ink's exact warning to native stderr on reuse and rerender the existing session. | Mapped | [sessions](cases.md#sessions) |
| `render.idle` | A tree without active work can render once and allow the process to finish. | `run` and `Renderer::is_idle` detect when no input, raw mode, animations, or pending work remain and unmount after rendering once. | Mapped | [exit-lifecycle](cases.md#exit-lifecycle) |
| `render.suspense` | Show a fallback while data is pending and reveal the resolved view. | SuspenseBoundary works in a manually driven DOM. The comparison does not exercise concurrent mode end to end. | Mapped | [suspense](cases.md#suspense) |
| `render.transitions` | Allow urgent updates to interrupt a concurrent transition. | `use_transition` and `start_transition` queue synchronous and async transitions so urgent input commits ahead of pending work. | Mapped | [concurrent](cases.md#concurrent) |
| `render.deferredValues` | Let urgent input render ahead of deferred values. | `use_deferred_value` retains the committed value (or optional initial value) during urgent renders and catches up on the deferred pass. | Mapped | [concurrent](cases.md#concurrent) |
| `render.errorBoundary` | Surface an uncaught component error and settle the session with failure. | Root render errors render `ErrorOverview`, run component and terminal cleanup, and settle `ExitWaiter`, `wait_until_exit` and `unmount` with `ExitResult::Error`; user `ErrorBoundary` still catches subtree errors. | Mapped | [errors](cases.md#errors) |
| `render.debugErrors` | Show component context, source excerpt and stack on render errors. | `ErrorOverview` and `ErrorReport` render the `ERROR` badge, message, component context, dim origin, highlighted source excerpt, stack frames and screen-reader labels in normal and debug modes. | Mapped | [errors](cases.md#errors) |

## Instance and application hooks

Ink 8.0.0 · [render.js](https://unpkg.com/ink@8.0.0/build/render.js) · [components/AppContext.js](https://unpkg.com/ink@8.0.0/build/components/AppContext.js) · [hooks/use-app.js](https://unpkg.com/ink@8.0.0/build/hooks/use-app.js) · [ink.js](https://unpkg.com/ink@8.0.0/build/ink.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `Instance.rerender` | Replace the root input while keeping the session and compatible component state. | `Session::rerender` and `Renderer::rerender` replace the `Root` tree in place, preserving state for matching components and resetting on key or component changes. | Mapped | [inline](cases.md#inline), [sessions](cases.md#sessions) |
| `Instance.unmount` | Stop rendering, release resources and restore terminal state. | `Renderer::unmount` consumes the renderer. Output and raw mode guards also clean up on drop. | Mapped | [exit](cases.md#exit), [tty](cases.md#tty) |
| `Instance.waitUntilExit` | Await the final value or rejection after unmount. | `Renderer::wait_until_exit` and `Renderer::exit_waiter` settle once with `ExitResult` (`Empty`, `Value`, or `Error`) after teardown flush completes. | Mapped | [exit](cases.md#exit), [exit-lifecycle](cases.md#exit-lifecycle) |
| `Instance.waitUntilRenderFlush` | Await pending render work and the stream flush barrier. | `Renderer::wait_until_render_flush` drains effects, settles throttled output and waits for writer acknowledgement across `WouldBlock`. | Mapped | [flush](cases.md#flush) |
| `Instance.cleanup` | Alias for releasing a live renderer. Repeated cleanup is harmless. | `Session::cleanup` and `Renderer::cleanup` tear down the live session and unregister its output stream once; repeated calls are no-ops. | Mapped | [sessions](cases.md#sessions) |
| `Instance.clear` | Remove the live region and keep the session ready to redraw. | `Renderer::clear` erases the live frame. Next render can restore it unchanged. | Mapped | [inline](cases.md#inline) |
| `useApp` | Read lifecycle controls inside a mounted component. | `use_app` returns App. | Mapped | [exit](cases.md#exit) |
| `useApp.exit` | Request unmount from the component tree. | `App::exit` records the first request for the host. | Mapped | [exit](cases.md#exit) |
| `useApp.exit.empty` | An omitted value resolves without a result. | `App::exit_empty` (and Ctrl+C or manual unmount) settles with `ExitResult::Empty`, distinct from `ExitResult::Value(0)`. | Mapped | [exit-lifecycle](cases.md#exit-lifecycle) |
| `useApp.exit.result` | Resolve with an arbitrary non-error value. | `App::exit_value` carries any `'static` value in `ExitValue` through `ExitResult::Value`. `App::exit(Ok(i32))` remains available for exit codes. | Mapped | [exit](cases.md#exit), [exit-lifecycle](cases.md#exit-lifecycle) |
| `useApp.exit.error` | Reject with the supplied Error. | An `io::Error` travels through unmount. | Mapped | [exit](cases.md#exit) |
| `useApp.waitUntilRenderFlush` | Let a component wait for pending writes before external work. | `App::wait_until_render_flush` returns a `RenderFlush` future that resolves after effects, writes and writer acknowledgement complete. | Mapped | [flush](cases.md#flush) |
| `useApp.suspendTerminal` | Let a component temporarily yield the terminal to a child program. | `App::suspend_terminal` and `App::suspend_terminal_async` yield terminal ownership from components, consistent with `Renderer::suspend`. | Mapped | [suspend](cases.md#suspend), [alternate](cases.md#alternate) |
| `useApp.suspendTerminal.callback` | Run a synchronous or async action and restore on completion or failure. | `App::suspend_terminal` runs synchronous callbacks (unwinding safely on panic) and `App::suspend_terminal_async` drives asynchronous callbacks, restoring modes and repainting on completion. | Mapped | [suspend](cases.md#suspend), [alternate](cases.md#alternate) |
| `useApp.suspendTerminal.manual` | With no callback, return a suspension handle. | `App::suspend_terminal_manual` returns a `SuspendFuture<TerminalSuspension>` handle (or a no-op handle in non-interactive and detached sessions). | Mapped | [resume](cases.md#resume) |
| `TerminalSuspension.resume` | Resume the session and wait for repaint. Repeated calls are safe. | `TerminalSuspension::resume` restores terminal modes and resolves after repaint flush acknowledgement; repeated calls on the same handle resolve immediately without affecting later suspensions. | Mapped | [resume](cases.md#resume) |
| `TerminalSuspension.[Symbol.asyncDispose]` | Restore on leaving an async resource scope. | Dropping `TerminalSuspension` without calling `resume` restores terminal modes and forces a full repaint on normal scope exit, early return or component unmount. | Mapped | [resume](cases.md#resume) |
| `useApp.suspendTerminal.nested` | Reject a second outstanding suspension. | Any overlapping manual, callback or host suspension while another interactive suspension is outstanding fails with Ink's exact error message. | Mapped | [resume](cases.md#resume) |
| `useApp.suspendTerminal.modes` | Pause input and output, release raw mode, cursor, paste, alternate buffer and keyboard mode. | Suspension pauses input and output, releases raw mode, cursor, bracketed paste, alternate screen and Kitty keyboard flags (cancelling pending probes), and restores active owners on resume. | Mapped | [suspend](cases.md#suspend), [alternate](cases.md#alternate) |
| `useApp.suspendTerminal.repaint` | Reacquire modes and force a full frame after resuming. | `Renderer::suspend` resumes and renders. Alternate output also restores static history. | Mapped | [alternate](cases.md#alternate) |

## Headless output

Ink 8.0.0 · [render-to-string.js](https://unpkg.com/ink@8.0.0/build/render-to-string.js) · [renderer.js](https://unpkg.com/ink@8.0.0/build/renderer.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `renderToString` | Return a synchronous string without taking terminal ownership. | Each call builds a fresh DOM and joins the rendered lines. | Mapped | [components](cases.md#components) |
| `renderToString.tree` | Render one tree and clean up its state. | Accepts a root component. Each call creates a fresh DOM. | Mapped | [components](cases.md#components) |
| `renderToString.columns` | Default 80. Set a virtual terminal width. | An explicit column count is required. | Mapped | [wrap](cases.md#wrap), [flex](cases.md#flex) |
| `renderToString.static` | Prepend committed static rows before live text. | Pending permanent groups render before the live tree, including layout-effect growth, removal and keyed replacement without trailing empty separators. | Mapped | [render-string](cases.md#render-string) |
| `renderToString.styles` | Preserve color when color is enabled for the string renderer. | Forced color preserves styles and background padding in both permanent and live rows. | Mapped | [S120](observations.md#s120), [S121](observations.md#s121) |
| `renderToString.hooks` | Return harmless defaults for hooks that need a live session. | Headless `App`, `FocusManager` and `InputStream` contexts return Ink-matching defaults and no-op mutators without touching terminal modes or registering live listeners. | Mapped | [render-string](cases.md#render-string) |
| `renderToString.effects` | Include synchronous layout updates in output and exclude later effect updates. | `use_layout_effect` commits synchronously with measured bounds and cleanup before return, while `use_effect` and spawned tasks stay excluded from output. | Mapped | [render-string](cases.md#render-string) |
| `renderToString.errors` | Propagate an uncaught render failure after cleanup. | `try_render_to_string` and `try_render_dom_to_string` propagate uncaught render, layout-effect and inline-nesting errors after full tree teardown while honoring `ErrorBoundary`. | Mapped | [render-string](cases.md#render-string) |

## Flush and teardown behavior

Ink 8.0.0 · [ink.js](https://unpkg.com/ink@8.0.0/build/ink.js) · [stream.js](https://unpkg.com/ink@8.0.0/build/stream.js) · [components/App.js](https://unpkg.com/ink@8.0.0/build/components/App.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `Instance.clear.modes` | Ignore clear in debug and non-interactive sessions. | `Output::clear` returns without writing or clearing the saved frame in debug and non-interactive modes, while erasing the live interactive frame idempotently across inline, incremental, fullscreen, alternate and screen-reader sessions. | Mapped | [clear](cases.md#clear) |
| `Instance.clear.unmount` | Keep the screen clear if unmount follows clear without a new render. | `Output::clear` records the cleared frame so unmount without a new render (including unchanged throttled updates) keeps the live region erased, while a new render redraws it. | Mapped | [clear](cases.md#clear) |
| `Instance.waitUntilRenderFlush.effects` | Let pending effects run, settle throttled output, and wait for writable stdout to acknowledge the writes. | `Renderer::wait_until_render_flush` and `App::wait_until_render_flush` run queued effects and commit their updates before settling throttled output and waiting on `Output::flush`. | Mapped | [flush](cases.md#flush) |
| `Instance.waitUntilRenderFlush.concurrent` | Wait for the next pending concurrent commit or exit. If already unmounting, await exit. | `Renderer::render_flush_waiter`, `Session::render_flush_waiter` and `wait_until_render_flush` advance pending concurrent commits, hold flush waiters across unmount until after exit settles (including error exits and failed streams), and resolve immediately after exit. | Mapped | [flush-concurrent](cases.md#flush-concurrent) |
| `Instance.waitUntilExit.idle` | Register cleanup on process beforeExit while waiting. | `Renderer::wait_until_exit` tears down idle sessions once no active input, raw mode, animation, or pending work remain. | Mapped | [exit-lifecycle](cases.md#exit-lifecycle) |
| `Instance.waitUntilExit.output` | Resolve or reject after the terminal shutdown write when the stream is writable. | `Renderer::wait_until_exit` and `ExitWaiter` wait across `WouldBlock` until the last writable shutdown write and flush complete before settling once. | Mapped | [exit-lifecycle](cases.md#exit-lifecycle) |
| `Instance.unmount.alternate` | Leave teardown output in the disposable buffer. Avoid replaying it onto the primary screen. | `Renderer::unmount` runs component cleanup before restoring the primary buffer. Logs and raw writes stay in the active buffer. Live-aware writes stop with the last frame. | Mapped | [buffers](cases.md#buffers), [alternate](cases.md#alternate) |
| `Instance.unmount.streams` | Account for destroyed or nonwritable output streams during teardown. | Teardown attempts every mode, listener and stream release independently across write failures and preserves the requested exit result or error without duplicate restoration. | Mapped | [cleanup](cases.md#cleanup) |
| `useApp.suspendTerminal.writes` | Suppress app writes and draws while another program owns the terminal. | Interactive suspension silences frames, stdout/stderr stream writes and app log requests without leaking them after resumption. | Mapped | [suspend](cases.md#suspend) |
| `useApp.suspendTerminal.failure` | Reclaim terminal ownership after a failed handoff or callback. | Failed sync/async callbacks, unwinding panics, and handoff or resumption raw-mode and write failures release suspension, recover all restorable modes independently, preserve reported errors and keep subsequent draws, suspensions and teardown working. | Mapped | [recovery](cases.md#recovery) |
