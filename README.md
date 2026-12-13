# dioxus-ink

A Rust library for building terminal applications with Dioxus 0.8. The goal is
full behavioral parity with [Ink 8.0.0](https://github.com/vadimdemedes/ink/releases/tag/v8.0.0).
Applications use RSX, components, hooks, and signals. Terminal libraries stay
private. The public API must never require or expose Ratatui types. See
[COMPARISON.md](COMPARISON.md) for side-by-side Ink and Rust syntax examples.

## Run an app

Check out the Dioxus 0.8 workspace in `../dioxus` alongside this repository.
Run the [counter](examples/counter.rs) in a terminal. Enter appends a completed
item and updates the live count. Press q or Ctrl+C to exit. With redirected
output the example prints one plain frame. The [status example](examples/status.rs)
shows the underlying Dioxus mutations.

```sh
cargo run --example counter
cargo run --example bokstav_code
cargo run --example status
cargo test --locked
```

```rust
use dioxus_ink::prelude::*;

#[component]
fn Message() -> Element {
    rsx! {
        row { border_style: "round", padding_x: 1,
            text { bold: true, "Ready" }
            spacer {}
            text { color: "green", "OK" }
        }
    }
}

let content = if std::env::var("FORCE_COLOR").is_ok_and(|s| !matches!(s.as_str(), "0" | "false")) {
    "\x1b[1mReady\x1b[22m  \x1b[32mOK\x1b[39m"
} else {
    "Ready  OK"
};
assert_eq!(render_to_string(Message, 13), format!("╭───────────╮\n│ {content} │\n╰───────────╯"));
```

Call `run(Message)` to use the built-in host. It checks stdout and CI to
choose interactive output and reads terminal events when stdin is a TTY.
Use `runtime::run_with_options` to select the alternate screen, keyboard
enhancements or screen-reader mode. `Options::default()` reads
`INK_SCREEN_READER=true`. Set `screen_reader` explicitly to override it.

For a custom host, mount a `VirtualDom` with `Renderer::mount` or pass input,
output and error streams to `Renderer::mount_with_streams`. A zero value for
either dimension requests detection. Send decoded events with `input`, or
use `read_input` for UTF-8 characters and ASCII control keys. Call `resize`
and `tick` as needed, then `unmount` for the exit result. Scheduled updates
share the `max_fps` limit. `render()` flushes pending updates immediately.
`Options::with_on_render` accepts a closure that runs after a frame write.
With `debug` enabled, each render appends a snapshot with permanent history.
Use explicit `unmount()` to write the final snapshot and report I/O errors.

- `render_to_string` uses the requested width. Unclipped content can extend
  past it. Set `FORCE_COLOR` to 0, 1, 2 or 3 for plain, basic, indexed or
  truecolor output. Embedded SGR codes retain their own colors.
- Use `row` and `column` with snake-case flex attributes. Dimensions accept
  cell counts or percentages. Border styles accept named presets and
  `BorderStyle` patterns. Attach a `use_box_ref()` handle with `box_ref`
  and use `measure_element(handle)` for absolute coordinates. It returns
  zeros before layout and after detach. `handle.measure()` returns `None` in
  those cases. `use_box_metrics(handle)` subscribes to parent-relative bounds.
  Passing a string ID retains the absolute-coordinate lookup.
- Nest `text`, `newline` and `transform` for inline content. A `transform_line`
  takes a Dioxus `AttributeValue::any_value` wrapping a `dioxus_ink::LineTransform`.
  A nonempty string outside `text` or a box inside `text` causes an invalid-input error.
  Use `try_render_to_string` or `TerminalTree::try_layout` to handle the
  error. The infallible versions panic on invalid nesting.
- `permanent` appends children after the last committed length.
  `use_static_items(&items, |item, index| ...)` runs a callback for new items
  with their absolute indices. Hidden additions count toward the committed
  length. A keyed remount starts a fresh list.
- `use_input(active, handler)` receives keys. `use_paste(active, handler)`
  receives pasted strings. `use_focus(id, active, auto_focus)` reports focus.
  `use_focus_manager().focused_id()` reads the current ID.
- `use_stdin()` reads from the shared input stream and balances raw-mode
  requests across components. Use `InputStream::with_raw_mode` to supply a
  mode setter with a custom reader. `use_stdin_data` observes component
  reads and `read_input`. Decoded `input` events carry no raw bytes.
- `use_stdout()` and `use_stderr()` queue data for the next host update.
  `write` restores the live view around each write. `write_raw` sends bytes
  directly on that update. `use_stdout().size()` tracks the viewport.
  On unmount, component logs and raw writes run before the alternate
  buffer closes. Writes that would repaint the view are ignored.
- `use_animation` accepts a duration or optional milliseconds. Pausing keeps
  the latest sample. Reactivation, interval changes and `reset()` restart
  the clock. `Renderer::next_animation_tick()` gives the earliest deadline
  among subscribers, measured from mount.
- `AriaState::default().checked(true)` supplies an ordered
  boolean state for `aria_state` in reader mode.
- `use_app()` provides `log` and `exit`. Cursor coordinates start at the
  top left of the live frame. `use_cursor(None)` hides the cursor.

For existing callers, `Options` gained `stdout_is_tty` and `kitty_flags`.
Use `..Options::default()` to fill unspecified fields. For a custom pipe,
set `stdout_is_tty` to false or use `Options::for_output(false)`. Interactive
TTYs can enter the alternate buffer and synchronize frame writes. Enabling
`kitty_keyboard` now requests disambiguation alone by default. Combine
`KittyFlags` to select other requests. Include `..` when destructuring
`Animation`, which retains a private reset handle.

## What parity means

**Full Ink 8.0.0 inventory coverage passes.** All [80 paired scenes](docs/ink-8/cases.md)
and [124 headless comparisons](docs/ink-8/observations.md) match pinned Ink 8.0.0,
including the 12 inputs that differed at `0a44e7d`. Every non-host row in the
[feature inventory](docs/ink-8/README.md) (460 of 483 rows, alongside 23 host-specific
rows) is mapped and linked to an executable comparison.

A Dioxus app should be able to reproduce every documented Ink interaction.
Rust names and ownership can differ. The reference is the
[versioned public API](https://github.com/vadimdemedes/ink/blob/v8.0.0/src/index.ts),
including [render options and lifecycle](https://github.com/vadimdemedes/ink/blob/v8.0.0/src/render.ts)
and [layout and style options](https://github.com/vadimdemedes/ink/blob/v8.0.0/src/styles.ts).
The table describes the target. Each row needs evidence before we claim parity.

| Area | Behavior to compare |
| --- | --- |
| Components | Compose boxes, nested text, spacers, explicit newlines, line transforms, and permanent output with reactive children. |
| Layout | Match flex sizing, percentages, wrapping, gaps, margins, padding, alignment, positioning, clipping, content offsets, and element and client measurements. |
| Text and borders | Preserve styled spans, colors, backgrounds, border styles, wrapping and truncation across grapheme clusters, wide characters, and multiline text. |
| Keyboard and paste | Support raw input, modifiers, key repeats and releases, Kitty keyboard negotiation, bracketed paste, active listeners, and configurable Ctrl+C handling. |
| Focus | Support autofocus, tab order, reverse navigation, active IDs, programmatic focus, and disabling or removing targets. |
| Output | Preserve scrollback, append static output once, update live frames, position the cursor, resize, and support alternate screens, pipes, debug output, and rendering to a string. |
| Runtime | Support custom streams, logging during redraws, render metrics, frame limits, animation clocks, incremental output, concurrent updates, and suspense. |
| Lifecycle | Support rerender, clear, flush, terminal suspension and resumption, unmount, exit results and errors, and cleanup on every exit path. |
| Accessibility | Provide screen-reader mode, visibility, labels, roles, and state. |

Compare equivalent programs at fixed terminal dimensions with the same stream
of input, resize events, and clock ticks. Check visible cells and styles,
scrollback, cursor state, focus, callbacks, and exit results. Include a
pseudo-terminal for interactive behavior and a pipe for non-interactive output.
Track differences explicitly, including any behavior tied to React or Node.js
that needs a Dioxus equivalent.

## Run the Ink comparisons

The [case list](tests/parity/runner.rs) pairs the [Dioxus scenes](tests/parity/scenes.rs)
with [Ink programs](tests/parity/compare.mjs). On a Unix host with Python 3.9+,
Node.js 22 or newer and npm, run the following from the repository root.

```sh
npm ci --prefix tests/parity --ignore-scripts
cargo run --locked --example parity
```

This runs all 80 paired scenes and the [headless replay](tests/parity/replay.py).
The replay builds a temporary Rust application offline and compares live
output on both sides with the recorded Ink strings. Both batches use matching
color settings. A mismatch fails the command.

Run `cargo run --locked --example parity -- --full` to enforce the full
[inventory](docs/ink-8/README.md). This also requires every non-host row
to be mapped and linked to an executable comparison, and exits with status 0
only when zero open rows remain. A single comparison may cover only one branch
of a feature.

`cargo test` exercises the Rust renderer and the checks for missing cases,
duplicates, absent values, differences and incomplete coverage. It does
not run Ink.

| Cases | Observations |
| --- | --- |
| `components`, `children`, `flex`, `position`, `insets`, `scroll`, `scroll-bounds`, `custom` | Sibling spacing, nesting errors, layout, clamped Unicode scroll bounds, clipping, style removal and custom borders |
| `metrics`, `refs`, `geometry`, `box-observers`, `window`, `cursor-commit` | Absolute and relative bounds, keyed identity, detach, resize, size detection and committed cursor updates |
| `wrap`, `truncate`, `width`, `spans`, `links`, `transforms`, `borders`, `border-colors`, `palette`, `depth`, `escapes` | Unicode wrapping, subcell widths, OSC 8 hyperlinks, captured transforms, styled cells, colors and terminal controls |
| `keys`, `input-chunks`, `input-keys`, `input-listeners`, `input-priority`, `paste`, `kitty`, `kitty-mode`, `kitty-events`, `focus`, `focus-identity`, `focus-navigation`, `tty`, `raw` | Chunked escapes and replies, logical text, listener order, discrete priority, fragmented paste and fallback, Kitty negotiation and key phases, focus traversal and raw mode ownership |
| `static`, `static-items`, `static-style`, `debug`, `debug-updates` | Permanent layouts, hidden items, debug snapshots and history |
| `inline`, `incremental`, `alternate`, `buffers`, `viewport`, `clear`, `pipe`, `sync`, `host-mode`, `console`, `cleanup` | Scrollback, overflow/shrink, clear modes, piped async lifetimes, console routing, signal/failure cleanup, screen restoration and synchronized writes |
| `streams`, `initial-streams`, `writers`, `sessions`, `render-string` | Session isolation and reuse, startup diagnostics, partial writes, repaint order and headless string effects/errors |
| `render`, `flush`, `flush-concurrent`, `concurrent`, `clock`, `scheduler`, `suspense`, `exit`, `exit-lifecycle`, `errors`, `suspend`, `resume`, `recovery` | Frame limits, flush barriers, concurrent transitions, animation clocks, error boundaries, exit settlement and terminal suspension/resumption/recovery |
| `accessibility`, `reader-mode`, `reader-live`, `reader-order`, `labels`, `roles`, `states` | Environment overrides, reading order, spoken content, nested roles, state transitions and duplicate suppression |

The [PTY driver](tests/parity/terminal.py) sends both programs the same terminal
events. The runner compares terminal state with xterm.js, normalizes plain
Unicode strings to NFC, and compares pipe output exactly. It checks that the
render callback follows the write and reports a finite duration. Wall-clock
durations vary by machine.

These are representative comparisons. The suite does not exhaust every style
combination, terminal emulator or concurrent scheduling order. Rust apps route
logs through `use_app().log` and `log_error` explicitly. Custom hosts can pass
decoded events. The built-in host handles terminal input directly.
