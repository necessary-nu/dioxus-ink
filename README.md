# dioxus-tui

A Rust library for building terminal applications with Dioxus 0.8. The goal is
full behavioral parity with [Ink 8.0.0](https://github.com/vadimdemedes/ink/releases/tag/v8.0.0).
Applications use RSX, components, hooks, and signals. Terminal libraries stay
private. The public API must never require or expose Ratatui types.

## Try the elements

The current crate builds a Dioxus virtual DOM with terminal tags and reactive
text. It does not paint a terminal yet. Check out the Dioxus 0.8 workspace in
`../dioxus` alongside this repository. Run the [status example](examples/status.rs)
to inspect the initial tags and the text patch after a signal changes.

```sh
cargo run --example status
cargo test
```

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
