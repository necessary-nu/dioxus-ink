# dioxus-tui

A Rust library for building terminal applications with Dioxus 0.8. The goal is
full behavioral parity with [Ink 8.0.0](https://github.com/vadimdemedes/ink/releases/tag/v8.0.0).
Applications use RSX, components, hooks, and signals. Terminal libraries stay
private. The public API must never require or expose Ratatui types.

## Run an app

Check out the Dioxus 0.8 workspace in `../dioxus` alongside this repository.
Run the [counter](examples/counter.rs) in a terminal. Enter appends a completed
item and updates the live count. Press q or Ctrl+C to exit. With redirected
output the example prints one plain frame. The [status example](examples/status.rs)
shows the underlying Dioxus mutations.

```sh
cargo run --example counter
cargo run --example status
cargo test --locked
```

```rust
use dioxus_tui::prelude::*;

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

Call `run(Message)` to run interactively. Use `runtime::run_with_options` for
alternate screen, enhanced keyboard input, or screen-reader mode. For custom
streams, mount a `VirtualDom` with `Renderer::mount`, pass decoded events to
`input`, call `resize` or `tick` as needed, and call `unmount` for the exit result.
The custom host owns raw mode. Each render flushes the writer.

- `render_to_string` uses the requested width for layout. Unclipped content
  can extend past that width. Set `FORCE_COLOR=1` for component styles in
  strings. Embedded SGR styles survive even when component colors are off.
- `row` and `column` accept flex attributes in snake case. Dimensions are
  cell counts or percentages. Use `id` and `use_box_metrics` for measurements.
- Nest styled `text`, `newline` and `transform` for inline content. A
  `transform_line` takes a Dioxus `AttributeValue::any_value` wrapping a
  `dioxus_tui::LineTransform`. Use `permanent` with keyed direct children
  to commit each item to scrollback once.
- `use_input(active, handler)` receives keys. `use_paste(active, handler)`
  receives pasted strings. `use_focus(id, active, auto_focus)` reports focus.
  `use_focus_manager().focused_id()` reads the current ID.
- `use_app()` provides `log` and `exit`. Cursor coordinates start at the
  top left of the live frame. `use_cursor(None)` hides the cursor.

## What parity means

**Full parity is still open.** The [Ink 8 feature inventory](docs/ink-8/README.md)
maps every public export, option and component prop to the current Rust API
or a gap. All [23 bundled scenes](docs/ink-8/cases.md) and
[124 headless comparisons](docs/ink-8/observations.md) matched at `b273954`,
including the 12 inputs that differed at `0a44e7d`.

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

This runs the 23 scenes and the [headless replay](tests/parity/replay.py).
The replay builds a temporary Rust application offline and compares live
output on both sides with the recorded Ink strings. Both batches use matching
color settings. A mismatch fails the command.

Run `cargo run --locked --example parity -- --full` to enforce the full
[inventory](docs/ink-8/README.md). This also requires every non-host row
to be mapped and linked to an executable comparison. It currently exits
with a failure and lists the open rows. A single comparison may cover
only one branch of a feature.

`cargo test` exercises the Rust renderer and the checks for missing cases,
duplicates, absent values, differences and incomplete coverage. It does
not run Ink.

| Cases | Observations |
| --- | --- |
| `components`, `flex`, `position`, `scroll`, `metrics` | Fixed-width strings, clipped cells, element and client sizes |
| `wrap`, `truncate`, `spans`, `borders` | Line breaks, Unicode text, colors, decorations and border cells |
| `keys`, `kitty`, `focus`, `tty` | Handler order, mode changes, focus IDs, paste, resize and raw mode restoration |
| `static`, `inline`, `alternate`, `debug` | Pipe output, permanent items, live rows, incremental writes, cursor and screen state through clear and suspension |
| `streams`, `render`, `clock`, `suspense`, `exit` | Log streams, callback timing, animation ticks, fallback and resolution, exit results and errors |
| `accessibility` | Spoken text with labels, roles, state and hidden content |

The [PTY driver](tests/parity/terminal.py) sends both programs the same terminal
events. The runner compares terminal state with xterm.js, normalizes plain
Unicode strings to NFC, and compares pipe output exactly. It checks that the
render callback follows the write and reports a finite duration. Wall-clock
durations vary by machine.

These are representative comparisons. The suite does not exhaust every style
combination, terminal emulator or concurrent scheduling order. Rust apps route
logs through `use_app().log` and `log_error` explicitly. Custom hosts supply
decoded events and own raw mode while `run` handles terminal input directly.
