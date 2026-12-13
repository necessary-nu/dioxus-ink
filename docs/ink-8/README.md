# Ink 8.0.0 feature inventory

**Full parity is still open.** At `5e3b4fc`, all [51 bundled scenes](cases.md) and [124 headless inputs](observations.md) matched Ink. The [full check](../../README.md#run-the-ink-comparisons) flags 102 inventory rows. Of those, 14 lack an equivalent, 57 have partial support and 31 have an implementation without a linked comparison.

The `ink` work breakdown assigned the original 253 gaps to 60 tasks. Of those tasks, 31 are complete. Search the [acceptance criteria](../spec/ink.md) for a feature name to find its nplan ID, the behavior to compare and the related rows. Run `nplan next` to see which tasks are ready. The final `ink.verify` task depends on all seven areas.

This inventory covers the [pinned npm package](../../tests/parity/package-lock.json), its [public entry point](https://github.com/vadimdemedes/ink/blob/v8.0.0/src/index.ts), [shipped declarations](https://unpkg.com/ink@8.0.0/build/index.d.ts) and [versioned guide](https://github.com/vadimdemedes/ink/blob/v8.0.0/readme.md). The [export index](#export-index) includes all **24 runtime exports and 24 type exports**. The chapters break them down into options, props, nested fields, named values and observable behavior. The scope is Ink core. Separate widget packages and arbitrary React, Node or terminal-emulator behavior are outside it.

## Regressions fixed since the initial inventory

The table describes the failures observed at `0a44e7d`. The current runner repeats each input with both renderers.

| Inputs | Dioxus behavior at `0a44e7d` |
| --- | --- |
| [S009](observations.md#s009) | With a nonshrinking child in a six-column frame, the adjacent B disappears. |
| [S051](observations.md#s051) | A two-line sibling starts two rows lower with a baseline override. |
| [S065](observations.md#s065) | Relative top and left offsets leave the child in its original cells. |
| [S068](observations.md#s068), [S070](observations.md#s070), [S072](observations.md#s072), [S074](observations.md#s074) | A numeric inset inside a bordered box places text against the border. The corresponding percentage examples matched. |
| [S102](observations.md#s102) | In one column, `a界b` wraps with a blank middle row where Ink prints `界`. |
| [S120](observations.md#s120), [S121](observations.md#s121) | With color forced, public string output loses foreground styling or a painted background and its trailing spaces. |
| [S122](observations.md#s122) | Embedded SGR escape parameters appear as visible characters. |
| [S124](observations.md#s124) | Uppercasing a nested transform gives `AcatZ` instead of `ACATZ`. The top-level control [S123](observations.md#s123) matches. |

[Replay all 124 inputs](observations.md#replay) or [run both suites](../../README.md#run-the-ink-comparisons). The [compatibility requirement](../spec/renderer.md#compatibility) calls for missing or different behavior to fail the parity check. The [coverage check](../../tests/parity/coverage.rs) also checks for missing rows and comparison links. A link identifies a case but cannot establish that it exercises every possible interaction.

## How to read the map

| Chapter | Mapped | Partial | Differs | Missing | Host | Rows | With comparisons |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [Rendering and lifecycle](runtime.md) | 31 | 22 | 0 | 10 | 0 | 63 | 34 |
| [Boxes and layout](layout.md) | 130 | 0 | 0 | 0 | 0 | 130 | 129 |
| [Text, color and composition](text.md) | 73 | 3 | 0 | 1 | 0 | 77 | 75 |
| [Input, focus and Kitty keyboard](input.md) | 53 | 28 | 0 | 1 | 0 | 82 | 48 |
| [Streams, measurements and animation](hooks.md) | 49 | 1 | 0 | 0 | 0 | 50 | 49 |
| [Accessibility](access.md) | 44 | 0 | 0 | 0 | 0 | 44 | 39 |
| [Host integration and element types](host.md) | 9 | 3 | 0 | 2 | 23 | 37 | 13 |
| **Total** | 389 | 57 | 0 | 14 | 23 | 483 | 387 |

- **Mapped** means source inspection found a corresponding mechanism. It can still have untested edge cases.
- **Partial** identifies a narrower API, a different default or a known limitation in the implementation.
- **Differs** links to an observed mismatch. A property and one of its values can both point to the same observation.
- **Missing** means there is no direct equivalent for that capability at the indicated layer. A custom host can sometimes supply it.
- **Host** records framework-specific details, including fields exposed by the element type. These are context for preserving behavior. The Rust API should keep backend types private.

A named comparison links to a [bundled program pair](cases.md). An S-number links to an [exact input and both results](observations.md). A dash means no paired observation was identified here. A link can cover just one branch of a row. The 483 rows include related properties, values, protocols and scenarios, so their counts do not measure a percentage of parity. Dotted names organize this inventory. For example, `render.stdout` denotes the stdout option to render, and `Text.wrap.hard` denotes a value of the wrap prop.

## Comparisons still needed

These further checks address gaps visible in the source. They describe proposed comparisons and carry no pass result.

| Area | Drive both programs | Compare |
| --- | --- | --- |
| [Lifecycle](runtime.md) | Queue a render, log, wait for flush, then exit with a value or error. Repeat with a slow writer and an unmount in flight. | Write and callback order, final result and exactly one cleanup. |
| [Suspension](runtime.md#instance-and-application-hooks) | Suspend from a component, run a failing callback, resume a manual handle twice, then try nesting. | Raw and paste modes during the handoff, output silence, keyboard flags, cursor, screen history and repaint completion. |
| [Scheduling](runtime.md#mount-and-schedule) | Combine rapid input, slow data and a deferred view with a higher-priority update. | Urgent echo, fallback and resolution order, skipped frames, time deltas and flush timing. |
| [Layout](layout.md) | Combine fractional dimensions, wrapping and baseline alignment. Scroll clipped Unicode text along each axis independently. | Outer and client geometry, origin, clipping and cells after each step. |
| [Text and permanent output](text.md) | Nest styled transforms across wrapped lines and pass a hyperlink through a line break. | Styled cells, link boundaries, line indices, callback counts and scrollback. |
| [Input](input.md) | Split escapes and paste markers across reads. Remove the last paste listener. Delay a Kitty reply and vary each flag. | Input text and key phases, fallback routing, push and pop bytes, timeout and cleanup. |
| [Focus](input.md#focus-and-traversal) | Reorder keyed targets, remove a focused child, call manager methods while disabled and send modified Tab and Escape releases. | Active IDs after each event and listener order. |
| [Accessibility](access.md) | Reverse reading order in nested rows and columns. Toggle a hidden ancestor while appending permanent items. | Spoken order, label substitution, state punctuation, wrapping and absence of hidden content. |
| [Terminal](host.md) | Exercise exact-height output, overflow, viewport shrink, failed writes and signal exit. | Earlier scrollback, final pipe output, mode transitions and restored terminal state. |

## Export index

Each row links to the declaration shipped with Ink 8.0.0. Follow the chapter link for details, limitations and evidence. [Box ARIA props](access.md), [Text ARIA props](access.md) and [Transform accessibilityLabel](access.md#reader-mode-and-content) are grouped together. [Static styles](text.md#static-styling-and-visibility) share the [box style fields](layout.md).

### Runtime exports

| Ink | Dioxus entry or limitation | Details |
| --- | --- | --- |
| `render` | `Renderer::mount`, `Renderer::mount_with_streams`, `run` and `run_with_options` | [Declaration](https://unpkg.com/ink@8.0.0/build/render.d.ts) · [Mount and schedule](runtime.md#mount-and-schedule) |
| `renderToString` | `render_to_string` and `try_render_to_string` | [Declaration](https://unpkg.com/ink@8.0.0/build/render-to-string.d.ts) · [Headless output](runtime.md#headless-output) |
| `Box` | row or column | [Declaration](https://unpkg.com/ink@8.0.0/build/components/Box.d.ts) · [Containers and dimensions](layout.md#containers-and-dimensions) |
| `Text` | `text` | [Declaration](https://unpkg.com/ink@8.0.0/build/components/Text.d.ts) · [Inline content and styles](text.md#inline-content-and-styles) |
| `Static` | `permanent` and `use_static_items` | [Declaration](https://unpkg.com/ink@8.0.0/build/components/Static.d.ts) · [Permanent output](text.md#permanent-output) |
| `Transform` | `transform` | [Declaration](https://unpkg.com/ink@8.0.0/build/components/Transform.d.ts) · [Spacing and transformation](text.md#spacing-and-transformation) |
| `Newline` | `newline` | [Declaration](https://unpkg.com/ink@8.0.0/build/components/Newline.d.ts) · [Spacing and transformation](text.md#spacing-and-transformation) |
| `Spacer` | `spacer` | [Declaration](https://unpkg.com/ink@8.0.0/build/components/Spacer.d.ts) · [Spacing and transformation](text.md#spacing-and-transformation) |
| `useInput` | `use_input` | [Declaration](https://unpkg.com/ink@8.0.0/build/hooks/use-input.d.ts) · [Input subscriptions and decoding](input.md#input-subscriptions-and-decoding) |
| `usePaste` | `use_paste` | [Declaration](https://unpkg.com/ink@8.0.0/build/hooks/use-paste.d.ts) · [Paste](input.md#paste) |
| `useApp` | `use_app` | [Declaration](https://unpkg.com/ink@8.0.0/build/hooks/use-app.d.ts) · [Instance and application hooks](runtime.md#instance-and-application-hooks) |
| `useStdin` | `use_stdin` | [Declaration](https://unpkg.com/ink@8.0.0/build/hooks/use-stdin.d.ts) · [Stream access and writes](hooks.md#stream-access-and-writes) |
| `useStdout` | `use_stdout` | [Declaration](https://unpkg.com/ink@8.0.0/build/hooks/use-stdout.d.ts) · [Stream access and writes](hooks.md#stream-access-and-writes) |
| `useStderr` | `use_stderr` | [Declaration](https://unpkg.com/ink@8.0.0/build/hooks/use-stderr.d.ts) · [Stream access and writes](hooks.md#stream-access-and-writes) |
| `useFocus` | `use_focus` | [Declaration](https://unpkg.com/ink@8.0.0/build/hooks/use-focus.d.ts) · [Focus and traversal](input.md#focus-and-traversal) |
| `useFocusManager` | `use_focus_manager` | [Declaration](https://unpkg.com/ink@8.0.0/build/hooks/use-focus-manager.d.ts) · [Focus and traversal](input.md#focus-and-traversal) |
| `useIsScreenReaderEnabled` | `use_is_screen_reader_enabled` | [Declaration](https://unpkg.com/ink@8.0.0/build/hooks/use-is-screen-reader-enabled.d.ts) · [Reader mode and content](access.md#reader-mode-and-content) |
| `useCursor` | `use_cursor` | [Declaration](https://unpkg.com/ink@8.0.0/build/hooks/use-cursor.d.ts) · [Cursor and viewport](hooks.md#cursor-and-viewport) |
| `useAnimation` | `use_animation` | [Declaration](https://unpkg.com/ink@8.0.0/build/hooks/use-animation.d.ts) · [Animation clock](hooks.md#animation-clock) |
| `useWindowSize` | `use_window_size` | [Declaration](https://unpkg.com/ink@8.0.0/build/hooks/use-window-size.d.ts) · [Cursor and viewport](hooks.md#cursor-and-viewport) |
| `useBoxMetrics` | `BoxRef::metrics` and `use_box_metrics` with a reference or string ID | [Declaration](https://unpkg.com/ink@8.0.0/build/hooks/use-box-metrics.d.ts) · [Snapshots and reactive layout](hooks.md#snapshots-and-reactive-layout) |
| `measureElement` | `measure_element`, `BoxRef::measure` and `Frame::measure` | [Declaration](https://unpkg.com/ink@8.0.0/build/measure-element.d.ts) · [Snapshots and reactive layout](hooks.md#snapshots-and-reactive-layout) |
| `kittyFlags` | `KittyFlags` | [Declaration](https://unpkg.com/ink@8.0.0/build/kitty-keyboard.d.ts) · [Kitty keyboard negotiation](input.md#kitty-keyboard-negotiation) |
| `kittyModifiers` | `KittyModifiers` | [Declaration](https://unpkg.com/ink@8.0.0/build/kitty-keyboard.d.ts) · [Kitty keyboard negotiation](input.md#kitty-keyboard-negotiation) |

### Types

| Ink | Dioxus entry or limitation | Details |
| --- | --- | --- |
| `RenderOptions` | `Options` and `FrameOptions` | [Declaration](https://unpkg.com/ink@8.0.0/build/render.d.ts) · [Mount and schedule](runtime.md#mount-and-schedule) |
| `Instance` | Renderer and its consuming unmount method | [Declaration](https://unpkg.com/ink@8.0.0/build/render.d.ts) · [Instance and application hooks](runtime.md#instance-and-application-hooks) |
| `RenderToStringOptions` | Explicit column count | [Declaration](https://unpkg.com/ink@8.0.0/build/render-to-string.d.ts) · [Headless output](runtime.md#headless-output) |
| `BoxProps` | TerminalAttributes on row and column | [Declaration](https://unpkg.com/ink@8.0.0/build/components/Box.d.ts) · [Containers and dimensions](layout.md#containers-and-dimensions) |
| `TextProps` | TerminalAttributes on text | [Declaration](https://unpkg.com/ink@8.0.0/build/components/Text.d.ts) · [Inline content and styles](text.md#inline-content-and-styles) |
| `AppProps` | `App` | [Declaration](https://unpkg.com/ink@8.0.0/build/components/AppContext.d.ts) · [Instance and application hooks](runtime.md#instance-and-application-hooks) |
| `StdinProps` | `use_stdin` and `InputStream` | [Declaration](https://unpkg.com/ink@8.0.0/build/components/StdinContext.d.ts) · [Stream access and writes](hooks.md#stream-access-and-writes) |
| `StdoutProps` | `OutputStream` from `use_stdout` | [Declaration](https://unpkg.com/ink@8.0.0/build/components/StdoutContext.d.ts) · [Stream access and writes](hooks.md#stream-access-and-writes) |
| `StderrProps` | `OutputStream` from `use_stderr` | [Declaration](https://unpkg.com/ink@8.0.0/build/components/StderrContext.d.ts) · [Stream access and writes](hooks.md#stream-access-and-writes) |
| `StaticProps` | Items and callback for `use_static_items`, or direct children and container attributes on `permanent` | [Declaration](https://unpkg.com/ink@8.0.0/build/components/Static.d.ts) · [Permanent output](text.md#permanent-output) |
| `TransformProps` | LineTransform and inline children | [Declaration](https://unpkg.com/ink@8.0.0/build/components/Transform.d.ts) · [Spacing and transformation](text.md#spacing-and-transformation) |
| `NewlineProps` | `count` | [Declaration](https://unpkg.com/ink@8.0.0/build/components/Newline.d.ts) · [Spacing and transformation](text.md#spacing-and-transformation) |
| `Key` | Key, KeyCode and KeyKind | [Declaration](https://unpkg.com/ink@8.0.0/build/hooks/use-input.d.ts) · [Key fields](input.md#key-fields) |
| `SuspendTerminal` | Renderer::suspend, host only | [Declaration](https://unpkg.com/ink@8.0.0/build/components/AppContext.d.ts) · [Instance and application hooks](runtime.md#instance-and-application-hooks) |
| `TerminalSuspension` | No component handle | [Declaration](https://unpkg.com/ink@8.0.0/build/components/AppContext.d.ts) · [Instance and application hooks](runtime.md#instance-and-application-hooks) |
| `AnimationResult` | `Animation` with `reset()` | [Declaration](https://unpkg.com/ink@8.0.0/build/hooks/use-animation.d.ts) · [Animation clock](hooks.md#animation-clock) |
| `WindowSize` | A pair of column and row counts | [Declaration](https://unpkg.com/ink@8.0.0/build/hooks/use-window-size.d.ts) · [Cursor and viewport](hooks.md#cursor-and-viewport) |
| `BoxMetrics` | `BoxMetrics` with parent-relative offsets | [Declaration](https://unpkg.com/ink@8.0.0/build/hooks/use-box-metrics.d.ts) · [Snapshots and reactive layout](hooks.md#snapshots-and-reactive-layout) |
| `UseBoxMetricsResult` | `Option<BoxMetrics>` from `BoxRef::metrics` | [Declaration](https://unpkg.com/ink@8.0.0/build/hooks/use-box-metrics.d.ts) · [Snapshots and reactive layout](hooks.md#snapshots-and-reactive-layout) |
| `CursorPosition` | A pair of column and row indices | [Declaration](https://unpkg.com/ink@8.0.0/build/log-update.d.ts) · [Cursor and viewport](hooks.md#cursor-and-viewport) |
| `ElementMetrics` | `Metrics` | [Declaration](https://unpkg.com/ink@8.0.0/build/measure-element.d.ts) · [Snapshots and reactive layout](hooks.md#snapshots-and-reactive-layout) |
| `DOMElement` | `BoxRef`, `NodeId` and `Node` | [Declaration](https://unpkg.com/ink@8.0.0/build/dom.d.ts) · [Element reference shape](host.md#element-reference-shape) |
| `KittyKeyboardOptions` | `Options.kitty_keyboard` and `Options.kitty_flags` | [Declaration](https://unpkg.com/ink@8.0.0/build/kitty-keyboard.d.ts) · [Kitty keyboard negotiation](input.md#kitty-keyboard-negotiation) |
| `KittyFlagName` | `KittyFlags` | [Declaration](https://unpkg.com/ink@8.0.0/build/kitty-keyboard.d.ts) · [Kitty keyboard negotiation](input.md#kitty-keyboard-negotiation) |

## Updating this inventory

When changing the reference version, compare both entry points in the [package manifest](https://unpkg.com/ink@8.0.0/package.json) against the export index. Follow aliases and inherited style fields through the declarations. Check default values and mode switches in the source linked in each chapter. Re-run both sets of comparisons, update the snapshot and chapter counts, and link new cases to the exact behavior they exercise. Keep a mismatch visible until the same input agrees on both sides.
