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

assert_eq!(render_to_string(Message, 13), "╭───────────╮\n│ Ready  OK │\n╰───────────╯");
```

Call `run(Message)` to run interactively. Use `runtime::run_with_options` for
alternate screen, enhanced keyboard input, or screen-reader mode. For custom
streams, mount a `VirtualDom` with `Renderer::mount`, pass decoded events to
`input`, call `resize` or `tick` as needed, and call `unmount` for the exit result.
The custom host owns raw mode. Each render flushes the writer.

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
