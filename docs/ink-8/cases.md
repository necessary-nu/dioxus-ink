# What the bundled comparisons exercise

[Inventory](README.md) · [Headless comparisons](observations.md) · [Setup and commands](../../README.md#run-the-ink-comparisons)

All 23 cases passed at `0a44e7d`. The [runner](../../tests/parity/runner.rs) checks case names and values. The [export check](../../tests/parity/compare.mjs#L508) looks for each runtime export in the catalog. It cannot detect a missing option, type field or interaction on its own.

Each row links to the two programs. [Shared live controls](../../tests/parity/scenes.rs#L271) drive the Rust jobs and accessibility scenes. The [comparison driver](../../tests/parity/compare.mjs#L508) normalizes plain strings to NFC, evaluates styled output and interactive checkpoints in [xterm.js](../../tests/parity/compare.mjs#L449), and compares pipe output as strings. The [PTY driver](../../tests/parity/terminal.py) checks terminal mode around a real subprocess. The [Rust color scenes](../../tests/parity/scenes.rs#L346) call `Frame::lines(true)` directly, so a passing color scene leaves public string output untested.

| Case | Ink | Dioxus | What the pair checks |
| --- | --- | --- | --- |
| <a name="components"></a>`components` | [JS](../../tests/parity/compare.mjs#L42) | [Rust](../../tests/parity/scenes.rs#L8) | Nested text, a horizontal spacer and an indexed transform over two explicit line breaks at width 16. |
| <a name="flex"></a>`flex` | [JS](../../tests/parity/compare.mjs#L56) | [Rust](../../tests/parity/scenes.rs#L22) | Percentage width, grow, gap, horizontal padding, left margin and alignment in 16 columns. |
| <a name="insets"></a>`insets` | [JS](../../tests/parity/compare.mjs#L214) | [Rust](../../tests/parity/scenes.rs#L43) | Compare measured bounds and painted cells against a fresh mount as a keyed box changes from static to relative and drops its position, size and insets. |
| <a name="position"></a>`position` | [JS](../../tests/parity/compare.mjs#L65) | [Rust](../../tests/parity/scenes.rs#L31) | Row reversal with wrapping, hidden content and an absolute plus sign. No inset inside a border. |
| <a name="custom"></a>`custom` | [JS](../../tests/parity/compare.mjs#L189) | [Rust](../../tests/parity/scenes.rs#L60) | Eight custom strings, repeated edge patterns, hidden sides, narrow boxes and measured client sizes. |
| <a name="scroll"></a>`scroll` | [JS](../../tests/parity/compare.mjs#L75) | [Rust](../../tests/parity/scenes.rs#L43) | Clip a one-row viewport at offsets (2,1) through a wide glyph. |
| <a name="metrics"></a>`metrics` | [JS](../../tests/parity/compare.mjs#L166) | [Rust](../../tests/parity/scenes.rs#L119) | All six element measurements. Only the four size fields of the reactive hook are printed. |
| <a name="window"></a>`window` | [JS](../../tests/parity/compare.mjs#L166) | [Rust](../../tests/parity/scenes.rs#L129) | Observe both dimensions at mount and after resizes with missing, zero and supplied dimensions. Check detected values and 80 by 24 defaults independently. |
| <a name="wrap"></a>`wrap` | [JS](../../tests/parity/compare.mjs#L83) | [Rust](../../tests/parity/scenes.rs#L51) | Combined accents across spans, wide text, word breaking and hard wrapping at six columns. |
| <a name="truncate"></a>`truncate` | [JS](../../tests/parity/compare.mjs#L91) | [Rust](../../tests/parity/scenes.rs#L60) | All four truncation names on two lines at width six. |
| <a name="borders"></a>`borders` | [JS](../../tests/parity/compare.mjs#L100) | [Rust](../../tests/parity/scenes.rs#L70) | Eight border presets in red with bottom disabled. Compares styled terminal cells. |
| <a name="spans"></a>`spans` | [JS](../../tests/parity/compare.mjs#L118) | [Rust](../../tests/parity/scenes.rs#L80) | Nested red and blue foregrounds, yellow background and all six text decorations. |
| <a name="border-colors"></a>`border-colors` | [JS](../../tests/parity/compare.mjs#L131) | [Rust](../../tests/parity/scenes.rs#L80) | Compare styled cells on all four sides and corners, explicit false dimming and restoration of global styles after removing side overrides. |
| <a name="static"></a>`static` | [JS](../../tests/parity/compare.mjs#L265) | [Rust](../../tests/parity/scenes.rs#L89) | Append jobs in a pipe and check the final live text. |
| <a name="keys"></a>`keys` | [JS](../../tests/parity/compare.mjs#L189) | [Rust](../../tests/parity/scenes.rs#L199) | Inactive listener, uppercase A, opted-out Ctrl+C, repeat, release and multiline paste. Rust injects decoded events. |
| <a name="kitty"></a>`kitty` | [JS](../../tests/parity/compare.mjs#L189) | [Rust](../../tests/parity/scenes.rs#L273) | Default, empty, individual and combined flag pushes and pops, associated-text implications and all eight modifier masks. |
| <a name="focus"></a>`focus` | [JS](../../tests/parity/compare.mjs#L224) | [Rust](../../tests/parity/scenes.rs#L155) | Autofocus, inactive target, Tab and backtab, global switch, removal and focus by ID. |
| <a name="tty"></a>`tty` | [JS](../../tests/parity/compare.mjs#L435) | [Rust](../../tests/parity/scenes.rs#L234) | Enter, Ctrl+A repeat and release, paste, resize, Ctrl+C and raw mode restoration in a pseudo-terminal. |
| <a name="inline"></a>`inline` | [JS](../../tests/parity/compare.mjs#L265) | [Rust](../../tests/parity/scenes.rs#L271) | Cursor at (2,0), clear, rerender, changed suffix, static item count and unmount in a terminal emulator. |
| <a name="incremental"></a>`incremental` | [JS](../../tests/parity/compare.mjs#L224) | [Rust](../../tests/parity/scenes.rs#L199) | Compare written text, silent frames, cursor positions and styled cells during a cursor-only move, repeated render, wide prefix, color change, combining mark edit, row deletion and growth. |
| <a name="alternate"></a>`alternate` | [JS](../../tests/parity/compare.mjs#L265) | [Rust](../../tests/parity/scenes.rs#L271) | Screen switches, terminal handoff and restored history. Rust uses a synchronous host callback. |
| <a name="debug"></a>`debug` | [JS](../../tests/parity/compare.mjs#L265) | [Rust](../../tests/parity/scenes.rs#L271) | Raw snapshot output with static and live content on a custom stream. |
| <a name="streams"></a>`streams` | [JS](../../tests/parity/compare.mjs#L354) | [Rust](../../tests/parity/scenes.rs#L360) | Explicit stdout and stderr writes with line endings in a pipe. No console interception. |
| <a name="render"></a>`render` | [JS](../../tests/parity/compare.mjs#L368) | [Rust](../../tests/parity/scenes.rs#L378) | Callback after output and finite duration. No assertion about a pending flush barrier. |
| <a name="clock"></a>`clock` | [JS](../../tests/parity/compare.mjs#L316) | [Rust](../../tests/parity/scenes.rs#L248) | Frame, time and delta at 20 FPS, then [controlled ticks](../../tests/parity/clock.txt) through pause, resume, reset, interval changes, clamping and nonfinite fallback. |
| <a name="suspense"></a>`suspense` | [JS](../../tests/parity/compare.mjs#L415) | [Rust](../../tests/parity/scenes.rs#L445) | Fallback followed by resolved content. Dioxus is manually driven. |
| <a name="exit"></a>`exit` | [JS](../../tests/parity/compare.mjs#L391) | [Rust](../../tests/parity/scenes.rs#L410) | Result 7, error message and cursor visibility during exit. |
| <a name="accessibility"></a>`accessibility` | [JS](../../tests/parity/compare.mjs#L256) | [Rust](../../tests/parity/scenes.rs#L109) | A checked checkbox with a text label and a hidden sibling in reader mode. |
| <a name="reader-mode"></a>`reader-mode` | [JS](../../tests/parity/compare.mjs#L265) | [Rust](../../tests/parity/scenes.rs#L119) | Compare the hook value and visual or spoken text for absent, `true`, `false`, `TRUE` and `1` environment values, both explicit overrides and the headless renderer. |
