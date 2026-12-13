# Streams, measurements and animation

[Inventory and key](README.md) · [Bundled cases](cases.md) · [Headless comparisons](observations.md)

The [geometry comparison](cases.md#geometry) checks absolute coordinates from `measureElement` and parent-relative positions from `useBoxMetrics`. In Rust, attach a handle from `use_box_ref()` to a box with `box_ref`. Read `measure_element(target)` for a snapshot or call `use_box_metrics(target)` to subscribe. The older `use_box_metrics("id")` lookup reports absolute bounds and expects unique IDs.

Rust sources include [runtime.rs](../../src/runtime.rs), [input.rs](../../src/input.rs), [output.rs](../../src/output.rs), [layout.rs](../../src/layout.rs), [frame.rs](../../src/frame.rs).

- [Stream access and writes](#stream-access-and-writes)
- [Cursor and viewport](#cursor-and-viewport)
- [Snapshots and reactive layout](#snapshots-and-reactive-layout)
- [Animation clock](#animation-clock)

## Stream access and writes

Ink 8.0.0 · [hooks/use-stdin.js](https://unpkg.com/ink@8.0.0/build/hooks/use-stdin.js) · [hooks/use-stdout.js](https://unpkg.com/ink@8.0.0/build/hooks/use-stdout.js) · [hooks/use-stderr.js](https://unpkg.com/ink@8.0.0/build/hooks/use-stderr.js) · [components/App.js](https://unpkg.com/ink@8.0.0/build/components/App.js) · [ink.js](https://unpkg.com/ink@8.0.0/build/ink.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `useStdin` | Get the input stream and raw mode controls. | Components get a shared reader and their own raw-mode requests from `use_stdin`. | Mapped | [raw](cases.md#raw) |
| `useStdin.stdin` | Read the configured stream and subscribe to data. | The `Stdin` handle implements `Read`. `use_stdin_data` observes bytes read by a component or through `Renderer::read_input`. | Mapped | [raw](cases.md#raw) |
| `useStdin.setRawMode` | Enable or disable raw input. Balance multiple owners and restore on final release. | `set_raw_mode` balances requests across owners. The renderer restores the previous mode after the final release or at teardown. | Mapped | [raw](cases.md#raw), [tty](cases.md#tty) |
| `useStdin.isRawModeSupported` | Query whether the input stream can provide raw mode. | `is_raw_mode_supported` reports the process terminal capability or a custom `InputStream::with_raw_mode` setter. | Mapped | [raw](cases.md#raw), [tty](cases.md#tty) |
| `useStdin.unsupported` | Requesting raw mode on an unsupported stream reports an error. Focus can skip the request. | Unsupported requests return `io::ErrorKind::Unsupported`. A failed enable can be retried without leaking a request. | Mapped | [raw](cases.md#raw) |
| `useStdout` | Get the output stream and a live-region-aware writer. | `use_stdout()` returns a handle to the configured output writer. | Mapped | [writers](cases.md#writers), [streams](cases.md#streams) |
| `useStdout.stdout` | Expose the writable stream with terminal dimensions and resize events. | `write_raw` sends bytes directly and `size()` subscribes to output dimensions. | Mapped | [writers](cases.md#writers) |
| `useStdout.write` | Write supplied data above the live view and preserve the view. | `write` queues bytes for the next host update, clearing and restoring the live view around each write. | Mapped | [writers](cases.md#writers), [streams](cases.md#streams) |
| `useStderr` | Get the error stream and an error writer compatible with live output. | `use_stderr()` returns a handle to the session’s configured error writer. | Mapped | [writers](cases.md#writers), [streams](cases.md#streams) |
| `useStderr.stderr` | Expose the configured writable error stream. | `write_raw` queues bytes for the error stream without touching the live view. | Mapped | [writers](cases.md#writers) |
| `useStderr.write` | Write supplied data to stderr while maintaining the live view. | `write` preserves data on the error stream while restoring the previous live frame on stdout. | Mapped | [writers](cases.md#writers), [streams](cases.md#streams) |
| `Streams.redraw` | Preserve live output when either writer emits during an interactive redraw. | Both handles share an ordered queue. Interactive writes restore the frame and cursor before the next write. | Mapped | [writers](cases.md#writers) |

## Cursor and viewport

Ink 8.0.0 · [hooks/use-cursor.js](https://unpkg.com/ink@8.0.0/build/hooks/use-cursor.js) · [log-update.js](https://unpkg.com/ink@8.0.0/build/log-update.js) · [hooks/use-window-size.js](https://unpkg.com/ink@8.0.0/build/hooks/use-window-size.js) · [utils.js](https://unpkg.com/ink@8.0.0/build/utils.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `useCursor` | Request a visible cursor relative to the live region, including for IME composition. | `use_cursor` accepts the requested position during render. | Mapped | [inline](cases.md#inline) |
| `useCursor.setCursorPosition` | Set a point or pass undefined to hide. Clear on unmount. | `use_cursor`(Some((x,y))) or `use_cursor`(None). `use_drop` clears the request. | Mapped | [inline](cases.md#inline) |
| `useCursor.commit` | Publish cursor requests at commit, excluding abandoned renders. | `use_cursor` stages requests during render and publishes only completed renders in the committed foreground tree, clearing on unmount or explicit `None`. | Mapped | [cursor-commit](cases.md#cursor-commit) |
| `CursorPosition.x` | Zero-based column from the left. | First usize in the tuple. Output checks frame bounds. | Mapped | [inline](cases.md#inline) |
| `CursorPosition.y` | Zero-based row from the top of live output. | Second usize in the tuple. The comparison uses row zero. | Mapped | [inline](cases.md#inline) |
| `useWindowSize` | Subscribe to stdout size, refresh on resize, unsubscribe at teardown. | `use_window_size` reads the App size signal. `Renderer::resize` updates it. | Mapped | [tty](cases.md#tty) |
| `WindowSize.columns` | Current width in cells. | First tuple field. PTY resizes from 40 to 32 columns. | Mapped | [tty](cases.md#tty) |
| `WindowSize.rows` | Current terminal height in rows. | The second field of `use_window_size` follows height-only resizes. | Mapped | [window](cases.md#window), [tty](cases.md#tty) |
| `useWindowSize.fallback` | Resolve missing dimensions via terminal-size, then 80 columns and 24 rows. | `run` requests detection. At mount and resize a zero dimension falls back to terminal detection or the corresponding default. | Mapped | [window](cases.md#window), [tty](cases.md#tty) |

## Snapshots and reactive layout

Ink 8.0.0 · [measure-element.js](https://unpkg.com/ink@8.0.0/build/measure-element.js) · [hooks/use-box-metrics.js](https://unpkg.com/ink@8.0.0/build/hooks/use-box-metrics.js) · [dom.js](https://unpkg.com/ink@8.0.0/build/dom.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `measureElement` | Read a Box after layout without subscribing. | `Frame::measure`(NodeId) returns `Option<Metrics>`. | Mapped | [metrics](cases.md#metrics) |
| `measureElement.node` | Measure a referenced DOMElement. | Use an ID in the host’s current tree and frame. | Mapped | [metrics](cases.md#metrics) |
| `measureElement.unavailable` | No layout yet gives zeros. Measure again after commit. | `measure_element(target)` returns zeros before layout and after detach. `target.measure()` returns `None` in those states. | Mapped | [geometry](cases.md#geometry) |
| `ElementMetrics.x` | Horizontal origin accumulated through ancestors. | Metrics.x in frame coordinates before scrolling. | Mapped | [metrics](cases.md#metrics) |
| `ElementMetrics.y` | Vertical origin accumulated through ancestors. | Metrics.y in frame coordinates before scrolling. | Mapped | [metrics](cases.md#metrics) |
| `ElementMetrics.width` | Outer width including borders. | Metrics.width. | Mapped | [metrics](cases.md#metrics) |
| `ElementMetrics.height` | Outer height including borders. | Metrics.height. | Mapped | [metrics](cases.md#metrics) |
| `ElementMetrics.clientWidth` | Exclude left and right borders but include padding. | Metrics.`client_width`. | Mapped | [metrics](cases.md#metrics) |
| `ElementMetrics.clientHeight` | Exclude top and bottom borders but include padding. | Metrics.`client_height`. | Mapped | [metrics](cases.md#metrics) |
| `measureElement.offsets` | Exclude viewport origin, earlier static rows and ancestor content offsets. | `measure_element` reads live layout coordinates before subtracting scroll offsets and excludes permanent rows. | Mapped | [geometry](cases.md#geometry) |
| `useBoxMetrics` | Subscribe to geometry changes for a tracked box. | `use_box_metrics` reads an App signal populated after drawing. | Mapped | [metrics](cases.md#metrics) |
| `useBoxMetrics.ref` | Track a nullable ref across attach, replacement and detach. | `use_box_metrics(target)` follows the attached `BoxRef` even with duplicate IDs. It returns `None` on detach. | Mapped | [box-observers](cases.md#box-observers), [refs](cases.md#refs) |
| `useBoxMetrics.layout` | Observe layout even when siblings change and the owner skips rendering. Compare just the six local fields. | The renderer updates each handle after layout. Subscribers rerender only when availability or one of the six local fields changes. | Mapped | [box-observers](cases.md#box-observers) |
| `BoxMetrics.width` | Reactive outer width. | Metrics.width. | Mapped | [metrics](cases.md#metrics) |
| `BoxMetrics.height` | Reactive outer height. | Metrics.height. | Mapped | [metrics](cases.md#metrics) |
| `BoxMetrics.left` | Horizontal position relative to the parent. | `target.metrics()` reports `BoxMetrics.left` relative to the parent. | Mapped | [geometry](cases.md#geometry) |
| `BoxMetrics.top` | Vertical position relative to the parent. | `target.metrics()` reports `BoxMetrics.top` relative to the parent. | Mapped | [geometry](cases.md#geometry) |
| `BoxMetrics.clientWidth` | Reactive width excluding borders. | Metrics.`client_width`. | Mapped | [metrics](cases.md#metrics) |
| `BoxMetrics.clientHeight` | Reactive height excluding borders. | Metrics.`client_height`. | Mapped | [metrics](cases.md#metrics) |
| `UseBoxMetricsResult.hasMeasured` | False with zeros before attachment and after detach. Distinguish a measured zero-sized box. | `target.metrics().is_some()` distinguishes attached boxes of zero size from absent measurements. | Mapped | [geometry](cases.md#geometry) |

## Animation clock

Ink 8.0.0 · [hooks/use-animation.js](https://unpkg.com/ink@8.0.0/build/hooks/use-animation.js) · [components/App.js](https://unpkg.com/ink@8.0.0/build/components/App.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `useAnimation` | Subscribe to a shared clock and return frame, time, delta and reset. | `use_animation` reads the shared elapsed time from `Renderer::tick` and returns a resettable snapshot. | Mapped | [clock](cases.md#clock) |
| `useAnimation.interval` | Default 100 ms. Clamp finite input to 1–2147483647 ms and fall back for nonfinite values. | Accepts a Duration or optional milliseconds. Missing and nonfinite values use 100 ms. Both forms clamp to the timer bounds. | Mapped | [clock](cases.md#clock) |
| `useAnimation.isActive` | Default true. Inactive subscribers stop ticking and retain the last values. Restart at zero on activation. | Pausing retains the latest sample. Reactivation starts at zero. An omitted setting (`None`) enables the clock. | Mapped | [clock](cases.md#clock) |
| `useAnimation.change` | Changing the normalized interval restarts the active clock at zero. | An active clock restarts only when the normalized interval changes. | Mapped | [clock](cases.md#clock) |
| `useAnimation.scheduler` | Share a timer between subscribers, coalesce throttled ticks and skip missed frames. | `Renderer::next_animation_tick` gives the earliest subscriber deadline. Late ticks skip missed frames. Each subscriber observes the frame limit, and removing the last one cancels the animation deadline. | Mapped | [scheduler](cases.md#scheduler), [clock](cases.md#clock) |
| `AnimationResult.frame` | Start at zero, then floor elapsed time divided by the interval. | Animation.frame uses integer division. | Mapped | [clock](cases.md#clock) |
| `AnimationResult.time` | Elapsed milliseconds since the current start. | Animation.time is a Duration updated when the frame changes. | Mapped | [clock](cases.md#clock) |
| `AnimationResult.delta` | Milliseconds since the previous delivered tick, initially zero. | Animation.delta is a Duration since the previous frame update. | Mapped | [clock](cases.md#clock) |
| `AnimationResult.reset` | Explicitly restart the clock and return zeros immediately. | `Animation::reset` requests a zero sample and restarts timing, including from earlier callbacks. | Mapped | [clock](cases.md#clock) |
