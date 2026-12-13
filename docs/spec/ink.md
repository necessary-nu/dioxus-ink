# Ink 8.0.0 parity work

These requirements break down the [compatibility target](renderer.md#compatibility)
for the 253 open [inventory rows](../ink-8/README.md) at `786f6c1`. Each rule ID
after `dtui:req:` is the corresponding nplan item. The inventory names below
identify its scope even as entries change status.

For each item, compare equivalent public Dioxus and Ink programs under the
same conditions. Link every assigned row to an executable comparison and
update its status from the result. For a mapped row without a comparison,
test the existing implementation and correct any discrepancy the test exposes.
Keep the [original headless observations](../ink-8/observations.md) as a baseline.

Use `cargo run --locked --example parity` for the regression suite and
`cargo run --locked --example parity -- --full` to see the remaining gaps.
An individual item can close when its own comparisons agree and its rows
are covered. Full compatibility requires all seven areas to pass.

## Match rendering, scheduling and session lifetime

### Configure input and error streams before mount

> [spec:dtui:req:ink.runtime.streams]
> The first render MUST use the configured input and error streams. Drive two sessions with separate readers and writers and compare which session receives input and startup diagnostics.
>
> [Mount and schedule](../ink-8/runtime.md#mount-and-schedule) covers `render.stdin`, `render.stderr`.

### Reuse live sessions and replace the root tree

> [spec:dtui:req:ink.runtime.sessions]
> Mounting twice on the same live output MUST match Ink’s warning and reuse behavior. Replace the root, compare retained component state, clean up twice, then remount on the same writer and check that listeners and state are fresh.
>
> [Mount and schedule](../ink-8/runtime.md#mount-and-schedule) covers `render.reuse`.
>
> [Instance and application hooks](../ink-8/runtime.md#instance-and-application-hooks) covers `Instance.rerender`, `Instance.cleanup`.

### Pace visual updates and report completed writes

> [spec:dtui:req:ink.runtime.frames]
> Visual updates MUST respect the configured frame limit. Replay rapid input, resize and timer updates with a controlled clock. Compare frame counts, final cells and the order of writes and captured render callbacks, including a delayed writer.
>
> [Mount and schedule](../ink-8/runtime.md#mount-and-schedule) covers `render.onRender`, `render.maxFps`.

### Support interruptible updates and deferred values

> [spec:dtui:req:ink.runtime.concurrent]
> With concurrent rendering enabled, urgent input MUST be able to interrupt a pending transition. Compare the order of echoed input, deferred content, suspense fallback and resolution with concurrency both enabled and disabled.
>
> [Mount and schedule](../ink-8/runtime.md#mount-and-schedule) covers `render.concurrent`, `render.transitions`, `render.deferredValues`.

### Expose a render flush barrier to components and hosts

> [spec:dtui:req:ink.runtime.flush]
> Both waiters MUST observe committed effects and the completion of pending writes. Request a flush during a throttled update and delay writer acknowledgement. Compare the effect, write, acknowledgement and continuation order.
>
> [Instance and application hooks](../ink-8/runtime.md#instance-and-application-hooks) covers `Instance.waitUntilRenderFlush`, `useApp.waitUntilRenderFlush`.
>
> [Flush and teardown behavior](../ink-8/runtime.md#flush-and-teardown-behavior) covers `Instance.waitUntilRenderFlush.effects`.

### Return exit values and settle idle sessions

> [spec:dtui:req:ink.runtime.exit]
> Exit MUST distinguish an omitted result, a returned value and a failure. Compare idle and explicitly stopped sessions with a slow writer. The waiter must settle once after the last writable shutdown operation.
>
> [Mount and schedule](../ink-8/runtime.md#mount-and-schedule) covers `render.idle`.
>
> [Instance and application hooks](../ink-8/runtime.md#instance-and-application-hooks) covers `Instance.waitUntilExit`, `useApp.exit.empty`, `useApp.exit.result`.
>
> [Flush and teardown behavior](../ink-8/runtime.md#flush-and-teardown-behavior) covers `Instance.waitUntilExit.idle`, `Instance.waitUntilExit.output`.

### Resolve flush requests during concurrent exit

> [spec:dtui:req:ink.runtime.pending]
> A pending concurrent flush MUST settle after the corresponding commit or exit. Request it before a suspended update, during unmount and after exit. Compare completion order and check that no waiter hangs.
>
> [Flush and teardown behavior](../ink-8/runtime.md#flush-and-teardown-behavior) covers `Instance.waitUntilRenderFlush.concurrent`.

### Report uncaught component errors through session exit

> [spec:dtui:req:ink.runtime.errors]
> Uncaught render errors MUST fail the session after cleanup. Exercise caught and uncaught errors in normal and debug modes. Compare error visibility, component context, source and stack information and the final failure result.
>
> [Mount and schedule](../ink-8/runtime.md#mount-and-schedule) covers `render.errorBoundary`, `render.debugErrors`.

### Match headless effects, hook defaults and errors

> [spec:dtui:req:ink.runtime.string]
> String rendering MUST include static rows and synchronous layout effects, exclude later effects and leave terminal modes untouched. Compare hook values and output for a successful tree and verify error propagation and cleanup on a throwing tree.
>
> [Headless output](../ink-8/runtime.md#headless-output) covers `renderToString.static`, `renderToString.hooks`, `renderToString.effects`, `renderToString.errors`.

### Respect clear across output modes and unmount

> [spec:dtui:req:ink.runtime.clear]
> Clear MUST leave debug and pipe output intact and erase the live interactive frame. Clear twice, then unmount with and without a new render. Compare final rows and scrollback.
>
> [Flush and teardown behavior](../ink-8/runtime.md#flush-and-teardown-behavior) covers `Instance.clear.modes`, `Instance.clear.unmount`.

### Yield terminal ownership for component callbacks

> [spec:dtui:req:ink.runtime.suspend]
> Suspension MUST silence application writes and input, release raw mode, cursor, bracketed paste, keyboard flags and alternate screen ownership, then restore them and repaint. Compare synchronous and asynchronous callbacks with updates and log requests during the handoff.
>
> [Instance and application hooks](../ink-8/runtime.md#instance-and-application-hooks) covers `useApp.suspendTerminal`, `useApp.suspendTerminal.callback`, `useApp.suspendTerminal.modes`.
>
> [Flush and teardown behavior](../ink-8/runtime.md#flush-and-teardown-behavior) covers `useApp.suspendTerminal.writes`.

### Resume manual terminal suspensions exactly once

> [spec:dtui:req:ink.runtime.resume]
> A manual suspension handle MUST reject a second outstanding suspension and restore the terminal on explicit resume or scope exit. Compare two resume calls, disposal without resume and the completion of the repaint.
>
> [Instance and application hooks](../ink-8/runtime.md#instance-and-application-hooks) covers `useApp.suspendTerminal.manual`, `TerminalSuspension.resume`, `TerminalSuspension.[Symbol.asyncDispose]`, `useApp.suspendTerminal.nested`.

### Recover terminal modes after failed suspension

> [spec:dtui:req:ink.runtime.recovery]
> Failed handoffs and failing or unwinding callbacks MUST release the outstanding suspension and recover all modes the session can restore. Inject failures during suspension and resumption and compare the reported error, next draw and final terminal state.
>
> [Flush and teardown behavior](../ink-8/runtime.md#flush-and-teardown-behavior) covers `useApp.suspendTerminal.failure`.

## Match box geometry, clipping and borders

### Expose stable box references for measurement

> [spec:dtui:req:ink.layout.refs]
> A component MUST be able to identify a specific mounted box for synchronous and reactive measurement. Compare references before and after a keyed reorder, a replacement and a detach, including siblings with identical string IDs.
>
> [Containers and dimensions](../ink-8/layout.md#containers-and-dimensions) covers `Box.ref`.

### Match static positioning and dynamic style removal

> [spec:dtui:req:ink.layout.position]
> A static box MUST ignore its insets and leave absolute descendants relative to their nearest positioned ancestor. Toggle position, size and insets off and compare measured rectangles and cells with a fresh mount after each change.
>
> [Containers and dimensions](../ink-8/layout.md#containers-and-dimensions) covers `Box.styleRemoval`.
>
> [Position, clipping and scrolling](../ink-8/layout.md#position-clipping-and-scrolling) covers `Box.position.static`.

### Compare scroll bounds through content and viewport changes

> [spec:dtui:req:ink.layout.scroll]
> Paired applications MUST derive clamped offsets from measured content and client sizes. Scroll both axes through a clipped Unicode child, then shrink content and resize the viewport. Compare offsets, boundary cells and neighboring text.
>
> [Position, clipping and scrolling](../ink-8/layout.md#position-clipping-and-scrolling) covers `Box.scrollBounds`.

### Render custom border corners and edges as strings

> [spec:dtui:req:ink.layout.custom]
> Custom borders MUST accept each of the eight parts independently while retaining named presets. Compare distinct corner and edge strings, repeated edge patterns, hidden sides and narrow boxes against Ink’s cells and client bounds.
>
> [Border presets, custom sides and colors](../ink-8/layout.md#border-presets-custom-sides-and-colors) covers `Box.borderStyle`, `Box.borderStyle.custom.topLeft`, `Box.borderStyle.custom.top`, `Box.borderStyle.custom.topRight`, `Box.borderStyle.custom.right`, `Box.borderStyle.custom.bottomRight`, `Box.borderStyle.custom.bottom`, `Box.borderStyle.custom.bottomLeft`, `Box.borderStyle.custom.left`.

### Compare foreground, fill and dimming on every border side

> [spec:dtui:req:ink.layout.border-colors]
> Paired scenes MUST compare all four sides and corners with global and per-side foreground, background and dimming. Toggle overrides, including explicit false, and compare styled cells before and after removal.
>
> [Border presets, custom sides and colors](../ink-8/layout.md#border-presets-custom-sides-and-colors) covers `Box.borderTopColor`, `Box.borderRightColor`, `Box.borderBottomColor`, `Box.borderLeftColor`, `Box.borderBackgroundColor`, `Box.borderTopBackgroundColor`, `Box.borderRightBackgroundColor`, `Box.borderBottomBackgroundColor`, `Box.borderLeftBackgroundColor`, `Box.borderDimColor`, `Box.borderTopDimColor`, `Box.borderRightDimColor`, `Box.borderBottomDimColor`, `Box.borderLeftDimColor`.

## Preserve inline and permanent content

### Validate inline nesting and empty text children

> [spec:dtui:req:ink.text.children]
> Empty, absent, numeric and nested text children MUST match Ink’s layout. Compare sibling positions and errors for raw text outside a text run, empty strings and boxes nested in text.
>
> [Inline content and styles](../ink-8/text.md#inline-content-and-styles) covers `Text.children`, `Text.constraints`.

### Match wrapping at zero and fractional widths

> [spec:dtui:req:ink.text.width]
> At zero width the renderer MUST preserve natural wrapped text and omit truncated text. Compare zero, subcell and one-cell widths across wrap and truncation modes using explicit line breaks and wide glyphs.
>
> [Line breaking and width](../ink-8/text.md#line-breaking-and-width) covers `Text.wrap.zero`.

### Compare named colors, bright variants and gray aliases

> [spec:dtui:req:ink.text.palette]
> Paired scenes MUST compare the named colors, bright variants and gray aliases in the inventory as foregrounds and backgrounds. Check styled cells and restoration of the parent color across adjacent spans.
>
> [Color syntax and terminal escapes](../ink-8/text.md#color-syntax-and-terminal-escapes) covers `Color.black`, `Color.green`, `Color.magenta`, `Color.cyan`, `Color.white`, `Color.blackBright`, `Color.redBright`, `Color.greenBright`, `Color.yellowBright`, `Color.blueBright`, `Color.magentaBright`, `Color.cyanBright`, `Color.whiteBright`, `Color.gray`, `Color.grey`.

### Convert RGB and indexed colors at each color depth

> [spec:dtui:req:ink.text.depth]
> Hexadecimal, RGB and indexed colors MUST follow Ink’s conversion at each forced color level and when color is disabled. Compare shorthand hex, whitespace, invalid and unset colors, nested resets and trailing background spaces.
>
> [Color syntax and terminal escapes](../ink-8/text.md#color-syntax-and-terminal-escapes) covers `Color.hex`, `Color.rgb`, `Color.ansi256`, `Color.unset`, `Color.depth`.

### Normalize colon SGR and discard cursor controls

> [spec:dtui:req:ink.text.escapes]
> Colon-form indexed colors, truecolor and underline MUST match Ink without affecting measurement. Compare styled cells across wraps and verify that ESC and C1 cursor movements and erasures leave no visible payload or cursor changes.
>
> [Color syntax and terminal escapes](../ink-8/text.md#color-syntax-and-terminal-escapes) covers `Text.ansi.colon`, `Text.ansi.cursor`.

### Preserve OSC hyperlinks across wraps and line breaks

> [spec:dtui:req:ink.text.links]
> OSC 8 links MUST survive wrapping and explicit newlines with the same visible spans and style boundaries as Ink. Compare link opening, closing and reopening around wide characters, adjacent plain text and truncation.
>
> [Line breaking and width](../ink-8/text.md#line-breaking-and-width) covers `Text.wrap.multiline`.
>
> [Color syntax and terminal escapes](../ink-8/text.md#color-syntax-and-terminal-escapes) covers `Text.ansi.osc`.

### Support captured transforms over styled and linked spans

> [spec:dtui:req:ink.text.transforms]
> Transforms MUST accept captured state and preserve the observable styles and links of their returned text. Compare callback inputs, line indices, call counts and styled output for nested and outer transforms across wrapping and clipping.
>
> [Spacing and transformation](../ink-8/text.md#spacing-and-transformation) covers `Transform.transform`, `Transform.styles`.

### Commit permanent items by slice and absolute index

> [spec:dtui:req:ink.text.static-items]
> Permanent output MUST match the slice and absolute indices Ink commits. Append, replace at constant length, reorder, shrink, append again and remount a keyed group. Compare callbacks and scrollback for every operation.
>
> [Permanent output](../ink-8/text.md#permanent-output) covers `Static.items`, `Static.children`, `Static.identity`.

### Match layout and visibility of permanent groups

> [spec:dtui:req:ink.text.static-style]
> Permanent groups MUST inherit the nearest background and honor wrapping, display, direction and position. Compare empty, hidden and newly visible batches, and verify default absolute column layout leaves the live frame in place.
>
> [Permanent output](../ink-8/text.md#permanent-output) covers `Static.style`, `Static.background`.
>
> [Static styling and visibility](../ink-8/text.md#static-styling-and-visibility) covers `Static.style.textWrap`, `Static.style.display`, `Static.style.flexDirection`, `Static.style.position`, `Static.visibility`.

## Match key, paste and focus handling

### Decode input runs and fragmented terminal sequences

> [spec:dtui:req:ink.input.chunks]
> Raw reads MUST preserve ordinary text runs, split special controls and buffer incomplete CSI and SS3 sequences. Replay every split point, isolated Escape timeouts and terminal replies. Compare ordered events and discarded replies.
>
> [Input subscriptions and decoding](../ink-8/input.md#input-subscriptions-and-decoding) covers `useInput.chunks`, `useInput.escapeSequences`, `useInput.incomplete`, `useInput.replies`.

### Deliver input text alongside decoded key fields

> [spec:dtui:req:ink.input.keys]
> Handlers MUST receive logical text alongside the key, including multicharacter input and nonprinting keys. Compare arrows, navigation, deletion, Ctrl+Space, Ctrl+letter, uppercase shift inference and legacy phases after replacing a handler.
>
> [Input subscriptions and decoding](../ink-8/input.md#input-subscriptions-and-decoding) covers `useInput.inputHandler`, `useInput.input`, `useInput.control`, `useInput.functional`.
>
> [Key fields](../ink-8/input.md#key-fields) covers `Key.upArrow`, `Key.downArrow`, `Key.leftArrow`, `Key.rightArrow`, `Key.pageDown`, `Key.pageUp`, `Key.home`, `Key.end`, `Key.escape`, `Key.backspace`, `Key.delete`, `Key.shift`, `Key.eventType`.

### Balance raw mode and dispatch active listeners in order

> [spec:dtui:req:ink.input.listeners]
> Only active subscriptions MUST receive input, in Ink’s subscription order. Toggle nested handlers, replace a callback, remove the last listener and compare the dispatch trace and raw mode transitions.
>
> [Input subscriptions and decoding](../ink-8/input.md#input-subscriptions-and-decoding) covers `useInput.isActive`, `useInput.order`.

### Apply discrete priority to keyboard updates

> [spec:dtui:req:ink.input.priority]
> A keyboard update MUST retain discrete event priority during deferred rendering. Send keys while another tree is suspended and compare callback, echo and deferred commit order.
>
> [Input subscriptions and decoding](../ink-8/input.md#input-subscriptions-and-decoding) covers `useInput.priority`.

### Buffer fragmented paste and route unhandled text

> [spec:dtui:req:ink.input.paste]
> An active paste listener MUST receive a complete literal payload despite fragmented markers and embedded controls. Compare mode changes and routing when listeners activate, deactivate or disappear, including fallback to input with no paste listener.
>
> [Paste](../ink-8/input.md#paste) covers `usePaste.isActive`, `usePaste.lifecycle`, `usePaste.fragments`, `usePaste.fallback`.

### Preserve focus identity and traversal on remount and reorder

> [spec:dtui:req:ink.input.focus]
> Focus targets MUST support generated stable IDs and explicit IDs. Compare autofocus, targeted focus, active IDs, raw mode requests and traversal after keyed reorder, reactivation, removal and replacement on supported and unsupported input streams.
>
> [Focus and traversal](../ink-8/input.md#focus-and-traversal) covers `useFocus`, `useFocus.id`, `useFocus.autoFocus`, `useFocus.isFocused`, `useFocus.focus`, `useFocus.order`.

### Match focus manager behavior while traversal is disabled

> [spec:dtui:req:ink.input.navigation]
> Disabling keyboard traversal MUST clear focus. Compare explicit next, previous and targeted focus calls while disabled, missing and inactive targets, wraparound and modified Tab and Escape press and release events.
>
> [Focus and traversal](../ink-8/input.md#focus-and-traversal) covers `useFocusManager.disableFocus`, `useFocusManager.focusNext`, `useFocusManager.focusPrevious`, `useFocusManager.focus`, `useFocusManager.escape`.

### Expose named Kitty flags and modifier masks

> [spec:dtui:req:ink.input.kitty-flags]
> Public keyboard options MUST accept the named Ink flags and expose modifier masks. Compare default and combined flag values, implicit all-key reporting for associated text and each modifier bit after removing the wire offset.
>
> [Kitty keyboard negotiation](../ink-8/input.md#kitty-keyboard-negotiation) covers `KittyKeyboardOptions.flags`, `kittyFlags`, `kittyFlags.disambiguateEscapeCodes`, `kittyFlags.reportAllKeysAsEscapeCodes`, `kittyModifiers`.
>
> [Kitty modifier masks](../ink-8/input.md#kitty-modifier-masks) covers `kittyModifiers.shift`, `kittyModifiers.alt`, `kittyModifiers.ctrl`, `kittyModifiers.super`, `kittyModifiers.hyper`, `kittyModifiers.meta`, `kittyModifiers.capsLock`, `kittyModifiers.numLock`.

### Decode Kitty key phases, alternate keys and associated text

> [spec:dtui:req:ink.input.kitty-events]
> Decoded Kitty events MUST preserve phase, alternate key codes, associated text and modifier distinctions. Compare press, repeat and release, all modifier and lock bits and multi-code-point input with the corresponding flags enabled and disabled.
>
> [Key fields](../ink-8/input.md#key-fields) covers `Key.meta`, `Key.super`, `Key.hyper`, `Key.capsLock`, `Key.numLock`.
>
> [Kitty keyboard negotiation](../ink-8/input.md#kitty-keyboard-negotiation) covers `kittyFlags.reportEventTypes`, `kittyFlags.reportAlternateKeys`, `kittyFlags.reportAssociatedText`.

### Negotiate Kitty keyboard modes and restore flags

> [spec:dtui:req:ink.input.kitty-mode]
> Omitted, automatic and forced keyboard modes MUST match Ink for TTYs, pipes and CI. Drive support replies before and after the 200 ms deadline, cancel a pending probe, and compare query, flag push and pop bytes and cleanup.
>
> [Mount and schedule](../ink-8/runtime.md#mount-and-schedule) covers `render.kittyKeyboard`.
>
> [Kitty keyboard negotiation](../ink-8/input.md#kitty-keyboard-negotiation) covers `KittyKeyboardOptions.mode`, `KittyKeyboardOptions.mode.auto`, `KittyKeyboardOptions.mode.enabled`.

## Expose streams, geometry and animation to components

### Expose stdin capabilities and balance raw mode owners

> [spec:dtui:req:ink.hooks.raw]
> Components MUST be able to access the configured reader, observe raw mode support and request or release raw input. Compare two owners, unsupported streams, errors and restoration on the final release.
>
> [Stream access and writes](../ink-8/hooks.md#stream-access-and-writes) covers `useStdin`, `useStdin.stdin`, `useStdin.setRawMode`, `useStdin.isRawModeSupported`, `useStdin.unsupported`.

### Expose live-aware stdout and stderr writers

> [spec:dtui:req:ink.hooks.writers]
> Component writers MUST preserve supplied data on the intended stream, expose output dimensions and resize notifications, and restore the live view around writes. Compare interleaved writes, partial lines and redraws with independent captured streams.
>
> [Stream access and writes](../ink-8/hooks.md#stream-access-and-writes) covers `useStdout`, `useStdout.stdout`, `useStdout.write`, `useStderr`, `useStderr.stderr`, `useStderr.write`, `Streams.redraw`.

### Resolve terminal dimensions and resize notifications

> [spec:dtui:req:ink.hooks.window]
> Window dimensions MUST follow the active output and update on resize. Compare rows and columns when both, one or neither dimension is available, including terminal-size detection and the 80 by 24 fallback.
>
> [Cursor and viewport](../ink-8/hooks.md#cursor-and-viewport) covers `WindowSize.rows`, `useWindowSize.fallback`.

### Publish cursor requests only on committed renders

> [spec:dtui:req:ink.hooks.cursor]
> Only committed renders MUST affect the visible cursor. Compare a suspended or abandoned render, its replacement and an explicit clear while holding text constant.
>
> [Cursor and viewport](../ink-8/hooks.md#cursor-and-viewport) covers `useCursor.commit`.

### Report local box coordinates and measurement availability

> [spec:dtui:req:ink.hooks.geometry]
> Measurement MUST distinguish an unattached reference from a measured zero-size box. Compare parent-relative offsets, absolute positions and client sizes with ancestor scrolling, static rows, detach and reattachment.
>
> [Snapshots and reactive layout](../ink-8/hooks.md#snapshots-and-reactive-layout) covers `measureElement.unavailable`, `measureElement.offsets`, `BoxMetrics.left`, `BoxMetrics.top`, `UseBoxMetricsResult.hasMeasured`.

### Notify box observers when sibling layout changes

> [spec:dtui:req:ink.hooks.metrics]
> Reactive metrics MUST follow the attached reference across replacement and detach. Move a sibling without rerendering the owner and compare notifications for changed local fields, unchanged bounds and duplicate IDs.
>
> [Snapshots and reactive layout](../ink-8/hooks.md#snapshots-and-reactive-layout) covers `useBoxMetrics.ref`, `useBoxMetrics.layout`.

### Expose animation reset and interval changes

> [spec:dtui:req:ink.hooks.clock]
> Animation state MUST match Ink’s frame, time and delta through interval normalization, pause, reactivation, change and explicit reset. Compare inactive values and zero-time restarts under identical clock ticks.
>
> [Animation clock](../ink-8/hooks.md#animation-clock) covers `useAnimation`, `useAnimation.interval`, `useAnimation.isActive`, `useAnimation.change`, `AnimationResult.reset`.

### Share animation ticks and coalesce missed frames

> [spec:dtui:req:ink.hooks.scheduler]
> Concurrent animation subscribers MUST share scheduling and skip missed frames consistently with Ink. Drive competing intervals through a long tick, a frame cap change and final unsubscribe. Compare frame indices, deltas and redraw counts.
>
> [Animation clock](../ink-8/hooks.md#animation-clock) covers `useAnimation.scheduler`.

## Match screen reader announcements

### Resolve reader mode from environment and explicit options

> [spec:dtui:req:ink.access.mode]
> The literal environment value true MUST enable reader mode unless explicitly overridden. Compare absent, true and false settings with both explicit overrides, the component hook and visible output.
>
> [Reader mode and content](../ink-8/access.md#reader-mode-and-content) covers `INK_SCREEN_READER`.

### Apply reader labels and suppress hidden subtrees

> [spec:dtui:req:ink.access.labels]
> Reader output MUST use nonempty box, text and transform labels and match the fallback for empty labels. Compare hidden descendants, callbacks, permanent items and whether visual transforms run in reader and visual modes.
>
> [Reader mode and content](../ink-8/access.md#reader-mode-and-content) covers `Box.aria-label`, `Box.aria-hidden`, `Text.aria-label`, `Transform.accessibilityLabel`.

### Compare spoken roles and nested role suppression

> [spec:dtui:req:ink.access.roles]
> Paired scenes MUST exercise each listed role alone and inside repeated and differing parent roles. Compare exact spoken prefixes, spacing and child content.
>
> [Roles](../ink-8/access.md#roles) covers `Box.aria-role.button`, `Box.aria-role.combobox`, `Box.aria-role.list`, `Box.aria-role.listbox`, `Box.aria-role.listitem`, `Box.aria-role.menu`, `Box.aria-role.menuitem`, `Box.aria-role.option`, `Box.aria-role.progressbar`, `Box.aria-role.radio`, `Box.aria-role.radiogroup`, `Box.aria-role.tab`, `Box.aria-role.tablist`, `Box.aria-role.table`, `Box.aria-role.textbox`, `Box.aria-role.timer`, `Box.aria-role.toolbar`.

### Format ordered accessibility states and omit false values

> [spec:dtui:req:ink.access.states]
> Reader state MUST include only true fields in the supplied order. Compare all listed states, mixed true and false values, removal of the final state and punctuation with and without a role.
>
> [Reader mode and content](../ink-8/access.md#reader-mode-and-content) covers `Box.aria-state`.
>
> [States](../ink-8/access.md#states) covers `Box.aria-state.busy`, `Box.aria-state.checked`, `Box.aria-state.disabled`, `Box.aria-state.expanded`, `Box.aria-state.multiline`, `Box.aria-state.multiselectable`, `Box.aria-state.readonly`, `Box.aria-state.required`, `Box.aria-state.selected`.

### Compare reading order and permanent announcements

> [spec:dtui:req:ink.access.order]
> Paired scenes MUST compare spaces, newlines and reversed order in rows, columns and root siblings. Toggle hidden ancestors and append permanent items. Compare each new announcement and the following live text.
>
> [Reading order and output](../ink-8/access.md#reading-order-and-output) covers `Reader.row`, `Reader.column`, `Reader.reverse`, `Reader.hidden`, `Reader.static`.

### Wrap reader output and suppress duplicate announcements

> [spec:dtui:req:ink.access.live]
> Interactive reader output MUST wrap to the terminal width, avoid duplicate announcements and bypass ordinary frame throttling. Compare cursor handling and spoken output through repeated renders, rapid updates and a resize.
>
> [Reading order and output](../ink-8/access.md#reading-order-and-output) covers `Reader.interactive`, `Reader.throttle`.

## Preserve terminal state across redraws and shutdown

### Select interactive output from TTY and CI settings

> [spec:dtui:req:ink.host.mode]
> Default interactivity MUST follow output TTY and CI detection, including CI=false. Compare mismatched input and output TTYs, a pipe and both explicit overrides. Check mode bytes and final content.
>
> [Terminal behavior](../ink-8/host.md#terminal-behavior) covers `Terminal.CI`.
>
> [Mount and schedule](../ink-8/runtime.md#mount-and-schedule) covers `render.interactive`.

### Keep piped sessions alive until work settles

> [spec:dtui:req:ink.host.pipe]
> A pipe MUST receive each permanent batch when committed and only the final live view on exit. Compare pending asynchronous work, an idle tree and explicit termination, including final newlines and absence of cursor control.
>
> [Terminal behavior](../ink-8/host.md#terminal-behavior) covers `Terminal.pipe`.

### Guard alternate screen entry and contain teardown output

> [spec:dtui:req:ink.host.alternate]
> Only eligible interactive TTY sessions MUST enter the alternate buffer. Compare enter and leave sequences, teardown logs, cursor state and primary scrollback for a TTY, a pipe and disabled interaction.
>
> [Terminal behavior](../ink-8/host.md#terminal-behavior) covers `Terminal.alternate`.
>
> [Mount and schedule](../ink-8/runtime.md#mount-and-schedule) covers `render.alternateScreen`.
>
> [Flush and teardown behavior](../ink-8/runtime.md#flush-and-teardown-behavior) covers `Instance.unmount.alternate`.

### Bracket terminal writes with synchronized output updates

> [spec:dtui:req:ink.host.sync]
> Supported interactive terminals MUST bracket frame writes with synchronized output mode 2026 as Ink does. Compare start and end bytes, unchanged frames, unsupported terminals and pipes.
>
> [Terminal behavior](../ink-8/host.md#terminal-behavior) covers `Terminal.synchronized`.

### Repaint changed rows without splitting styled or wide cells

> [spec:dtui:req:ink.host.incremental]
> Incremental rendering MUST leave unchanged rows untouched and support cursor-only updates. Compare byte traces and emulated cells after changes to wide or styled prefixes, shorter lines, removed rows and identical frames.
>
> [Terminal behavior](../ink-8/host.md#terminal-behavior) covers `Terminal.unchanged`, `Terminal.cursorOnly`, `Terminal.incremental`.
>
> [Mount and schedule](../ink-8/runtime.md#mount-and-schedule) covers `render.incrementalRendering`.

### Preserve scrollback through overflow and viewport shrink

> [spec:dtui:req:ink.host.viewport]
> Inline and alternate rendering MUST match Ink at exact terminal height, overflow and subsequent shrink. Compare viewport rows, earlier scrollback, cursor and replayed content after full clears and resize.
>
> [Terminal behavior](../ink-8/host.md#terminal-behavior) covers `Terminal.viewport`.

### Route application logging around live output

> [spec:dtui:req:ink.host.console]
> A Dioxus application MUST be able to route ordinary logging through live-aware streams and restore prior logging behavior before cleanup. Compare standard and error logs, opt-out, debug mode and behavior after unmount.
>
> [Terminal behavior](../ink-8/host.md#terminal-behavior) covers `Terminal.console`.
>
> [Mount and schedule](../ink-8/runtime.md#mount-and-schedule) covers `render.patchConsole`.

### Restore terminal modes after signal and writer failures

> [spec:dtui:req:ink.host.cleanup]
> Shutdown MUST attempt to release raw mode, paste, keyboard flags, cursor, screen, listeners and stream ownership even after a write failure. Compare normal exit, signal exit and failed writers for cleanup order, final result and duplicate restoration.
>
> [Terminal behavior](../ink-8/host.md#terminal-behavior) covers `Terminal.signal`, `Terminal.cleanup`.
>
> [Flush and teardown behavior](../ink-8/runtime.md#flush-and-teardown-behavior) covers `Instance.unmount.streams`.

### Append debug snapshots without ordinary frame suppression

> [spec:dtui:req:ink.host.debug]
> Debug rendering MUST append snapshots with permanent history even when the ordinary frame limiter would suppress them. Compare rapid and identical updates, new permanent items and exit on captured streams.
>
> [Terminal behavior](../ink-8/host.md#terminal-behavior) covers `Terminal.debug`.
>
> [Mount and schedule](../ink-8/runtime.md#mount-and-schedule) covers `render.debug`.

## Final verification

### Verify full Ink 8.0.0 compatibility

> [spec:dtui:req:ink.verify]
> The full parity check MUST pass against pinned Ink 8.0.0 with no open inventory rows. Verify every non-host capability has a working example and a live comparison, and that removing a case, changing a result or leaving a capability unsupported causes failure. Run both the scene suite and the headless replay.
