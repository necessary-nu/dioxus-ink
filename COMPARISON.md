# Ink 8.0.0 vs `dioxus-ink`

`dioxus-ink` is a Rust port of [Ink 8.0.0](https://github.com/vadimdemedes/ink/releases/tag/v8.0.0) built on Dioxus 0.8. It preserves Ink's layout, text wrapping, styling, input, focus, Kitty keyboard, screen-reader, and session lifecycle semantics while using idiomatic Rust and Dioxus RSX.

For the full 483-row compatibility matrix and paired test suite, see the [Ink 8.0.0 feature inventory](docs/ink-8/README.md).

## Quick reference

| Ink 8.0.0 (TypeScript / JSX) | `dioxus-ink` (Rust / RSX) |
| --- | --- |
| `import { ... } from 'ink'` | `use dioxus_ink::prelude::*;` |
| `render(<App />)` | `run(App)` or `render(App, writer, Options::default())` |
| `render(<App />, options)` | `run_with_options(App, options)` or `render(App, writer, options)` |
| `renderToString(<App />, { columns })` | `render_to_string(App, columns)` / `try_render_to_string(App, columns)` |
| `<Box>` (`flexDirection="row"` default) | `row { ... }` |
| `<Box flexDirection="column">` | `column { ... }` |
| `<Text>` | `text { ... }` |
| `<Spacer />` | `spacer {}` |
| `<Newline count={2} />` | `newline { count: 2 }` |
| `<Transform transform={(line, i) => ...}>` | `transform { transform_line: \|line: &str, i\| ..., ... }` |
| `<Static items={items}>{(item, i) => ...}</Static>` | `permanent { ... }` or `use_static_items(&items, \|item, i\| ...)` |
| `useState` / `useEffect` / `useMemo` | `use_signal` / `use_effect` / `use_memo` |
| `useInput((input, key) => ...)` | `use_input(true, \|key\| ...)` / `use_input_with_text(true, \|text, key\| ...)` |
| `usePaste(text => ...)` | `use_paste(true, \|text\| ...)` |
| `useFocus({ id, isActive, autoFocus })` | `use_focus(FocusOptions::default().id("...").active(true).auto_focus(true))` |
| `useFocusManager()` | `use_focus_manager()` |
| `useApp()` | `use_app()` |
| `useStdin()` / `useStdout()` / `useStderr()` | `use_stdin()` / `use_stdout()` / `use_stderr()` |
| `useWindowSize()` | `use_window_size()` |
| `useCursor()` (`setCursorPosition`) | `use_cursor(Some((x, y)))` / `use_cursor(None)` |
| `useAnimation({ interval, isActive })` | `use_animation(Duration::from_millis(100), true)` |
| `useRef` + `measureElement(ref.current)` | `use_box_ref()` + `box_ref: handle` + `measure_element(handle)` |
| `useBoxMetrics(ref)` | `use_box_metrics(handle)` |
| `useIsScreenReaderEnabled()` | `use_is_screen_reader_enabled()` |
| `useTransition` / `startTransition` / `useDeferredValue` | `use_transition` / `start_transition` / `use_deferred_value` |
| `kittyFlags` / `kittyModifiers` | `KittyFlags` / `KittyModifiers` |

---

## Rendering and lifecycle

### Running a CLI application

**Ink**

```tsx
import React from 'react';
import { render, Box, Text } from 'ink';

function App() {
    return (
        <Box borderStyle="round" paddingX={1}>
            <Text bold color="green">Hello from Ink</Text>
        </Box>
    );
}

const instance = render(<App />, {
    alternateScreen: true,
    exitOnCtrlC: true,
    maxFps: 30,
});
await instance.waitUntilExit();
```

**`dioxus-ink`**

```rust
use dioxus_ink::{prelude::*, runtime::run_with_options};

#[component]
fn App() -> Element {
    rsx! {
        row { border_style: "round", padding_x: 1,
            text { bold: true, color: "green", "Hello from dioxus-ink" }
        }
    }
}

fn main() -> std::io::Result<()> {
    let options = Options {
        alternate_screen: true,
        exit_on_ctrl_c: true,
        max_fps: 30,
        ..Options::default()
    };
    run_with_options(App, options)?;
    Ok(())
}
```

For default options, call `run(App)?`.

### Managed sessions (`rerender`, `clear`, `flush`, `unmount`)

**Ink**

```tsx
const app = render(<Status label="loading" />);
await app.waitUntilRenderFlush();
app.rerender(<Status label="done" />);
app.clear();
app.unmount();
await app.waitUntilExit();
app.cleanup();
```

**`dioxus-ink`**

```rust
use dioxus_ink::prelude::*;

let session = render(
    Root::with_props(Status, StatusProps { label: "loading" }),
    std::io::stdout(),
    Options::default(),
)?;
session.wait_until_render_flush()?;
session.rerender(Root::with_props(Status, StatusProps { label: "done" }))?;
session.clear()?;
session.unmount()?;
let exit = session.wait_until_exit()?;
session.cleanup()?;
```

For full manual control over a custom `io::Write` sink (tests, embedded hosts, custom event loops), mount a `VirtualDom` directly with `Renderer::mount` or `Renderer::mount_with_streams`.

### Headless string rendering

**Ink**

```tsx
import { renderToString } from 'ink';

const output = renderToString(<App />, { columns: 40 });
```

**`dioxus-ink`**

```rust
use dioxus_ink::prelude::*;

let output = render_to_string(App, 40);
// Or return io::Result<String> instead of panicking on invalid text nesting:
let checked = try_render_to_string(App, 40)?;
```

---

## Layout, boxes, and borders

Ink uses a single `<Box>` component whose default `flexDirection` is `"row"`. `dioxus-ink` splits this into `row` (horizontal default) and `column` (vertical default); both still accept `flex_direction` (`"row"`, `"column"`, `"row-reverse"`, `"column-reverse"`) and all Flexbox attributes in `snake_case`.

### Flex layout, spacing, positioning, and clipping

**Ink**

```tsx
<Box
    flexDirection="column"
    width="50%"
    minHeight={6}
    paddingX={2}
    paddingY={1}
    gap={1}
    justifyContent="space-between"
    alignItems="center"
    overflow="hidden"
>
    <Box position="relative" top={1} left={2}>
        <Text>Offset content</Text>
    </Box>
    <Spacer />
    <Box borderStyle="double" borderColor="cyan" borderTopColor="yellow">
        <Text>Footer</Text>
    </Box>
</Box>
```

**`dioxus-ink`**

```rust
rsx! {
    column {
        width: "50%",
        min_height: 6,
        padding_x: 2,
        padding_y: 1,
        gap: 1,
        justify_content: "space-between",
        align_items: "center",
        overflow: "hidden",
        row { position: "relative", top: 1, left: 2,
            text { "Offset content" }
        }
        spacer {}
        row { border_style: "double", border_color: "cyan", border_top_color: "yellow",
            text { "Footer" }
        }
    }
}
```

### Custom border styles

**Ink**

```tsx
<Box
    borderStyle={{
        topLeft: '┌', top: '─', topRight: '┐',
        right: '│', bottomRight: '┘', bottom: '─',
        bottomLeft: '└', left: '│',
    }}
>
    <Text>Custom</Text>
</Box>
```

**`dioxus-ink`**

```rust
let custom = BorderStyle {
    top_left: "┌",
    top: "─",
    top_right: "┐",
    right: "│",
    bottom_right: "┘",
    bottom: "─",
    bottom_left: "└",
    left: "│",
};

rsx! {
    row { border_style: custom,
        text { "Custom" }
    }
}
```

---

## Text, transforms, and permanent output

### Styled text, wrapping, and explicit newlines

**Ink**

```tsx
<Text color="green" backgroundColor="#102030" bold underline wrap="truncate-end">
    Status: <Text dimColor italic>running</Text>
    <Newline count={2} />
    <Text inverse strikethrough>done</Text>
</Text>
```

**`dioxus-ink`**

```rust
rsx! {
    text { color: "green", background_color: "#102030", bold: true, underline: true, wrap: "truncate-end",
        "Status: "
        text { dim_color: true, italic: true, "running" }
        newline { count: 2 }
        text { inverse: true, strikethrough: true, "done" }
    }
}
```

### Line transforms

**Ink**

```tsx
<Transform transform={(line, index) => `${index + 1}: ${line.toUpperCase()}`}>
    <Text>{'alpha\nbeta'}</Text>
</Transform>
```

**`dioxus-ink`**

```rust
rsx! {
    transform {
        transform_line: |line: &str, index| format!("{}: {}", index + 1, line.to_uppercase()),
        text { "alpha\nbeta" }
    }
}
```

Closures capturing local state work directly (or wrap in `TextTransform::from(...)` when you want to share/clone a handle across renders so identity is preserved).

### Permanent scrollback (`<Static>` vs `permanent`)

**Ink**

```tsx
<Static items={logs}>
    {(entry, index) => (
        <Box key={entry.id}>
            <Text color="green">✓ [{index}] {entry.title}</Text>
        </Box>
    )}
</Static>
```

**`dioxus-ink`**

```rust
// Option A: direct children inside `permanent`
rsx! {
    permanent {
        for (index, entry) in logs.iter().enumerate() {
            row { key: "{entry.id}",
                text { color: "green", "✓ [{index}] {entry.title}" }
            }
        }
    }
}

// Option B: `use_static_items` to invoke the builder only for newly appended items
let static_block = use_static_items(&logs, |entry, index| {
    rsx! {
        row { key: "{entry.id}",
            text { color: "green", "✓ [{index}] {entry.title}" }
        }
    }
});
```

---

## Input, paste, and Kitty keyboard protocol

### Keyboard input (`useInput`)

**Ink**

```tsx
import { useInput, useApp } from 'ink';

function Prompt() {
    const { exit } = useApp();
    useInput((input, key) => {
        if (input === 'q') exit();
        if (key.leftArrow) { /* move left */ }
        if (key.ctrl && input === 's') { /* save */ }
    }, { isActive: true });
}
```

**`dioxus-ink`**

```rust
use dioxus_ink::prelude::*;

#[component]
fn Prompt() -> Element {
    let app = use_app();

    // Match on structured Key / KeyCode:
    use_input(true, move |key| {
        if key.is_release() {
            return;
        }
        match key.code {
            KeyCode::Char('q') => app.exit(Ok(0)),
            KeyCode::Left => { /* move left */ }
            KeyCode::Char('s') if key.ctrl => { /* save */ }
            _ => {}
        }
    });

    // Or receive `(input, key)` just like Ink:
    use_input_with_text(true, move |input, key| {
        if input == "q" && !key.is_release() {
            app.exit(Ok(0));
        }
    });

    rsx! { text { "Press q to quit" } }
}
```

### Bracketed paste (`usePaste`)

**Ink**

```tsx
usePaste(text => {
    setBuffer(prev => prev + text);
}, { isActive: editing });
```

**`dioxus-ink`**

```rust
use_paste(editing, move |text| {
    buffer.write().push_str(&text);
});
```

### Kitty keyboard protocol

**Ink**

```tsx
import { render, kittyFlags } from 'ink';

render(<App />, {
    kittyKeyboard: {
        mode: 'auto',
        flags: [kittyFlags.disambiguateEscapeCodes, kittyFlags.reportEventTypes],
    },
});
```

**`dioxus-ink`**

```rust
use dioxus_ink::{prelude::*, runtime::run_with_options};

let options = Options::default().with_kitty_keyboard(
    KittyKeyboardOptions::default()
        .with_mode(KittyKeyboardMode::Auto)
        .with_flags(KittyFlags::DISAMBIGUATE_ESCAPE_CODES | KittyFlags::REPORT_EVENT_TYPES),
);
run_with_options(App, options)?;
```

---

## Focus management

**Ink**

```tsx
import { useFocus, useFocusManager, Box, Text } from 'ink';

function Item({ id, label }: { id: string; label: string }) {
    const { isFocused } = useFocus({ id, isActive: true, autoFocus: id === 'first' });
    return <Text color={isFocused ? 'green' : undefined}>{label}</Text>;
}

function List() {
    const { focusNext, focusPrevious, focus, activeId } = useFocusManager();
    // ...
}
```

**`dioxus-ink`**

```rust
use dioxus_ink::prelude::*;

#[component]
fn Item(id: String, label: String) -> Element {
    let focused = use_focus(
        FocusOptions::default()
            .id(id.clone())
            .active(true)
            .auto_focus(id == "first"),
    );
    let color = focused.is_focused.then_some("green");
    rsx! { text { color, "{label}" } }
}

#[component]
fn List() -> Element {
    let manager = use_focus_manager();
    let active_id = manager.focused_id();
    // manager.focus_next(), manager.focus_previous(), manager.focus("second"),
    // manager.enable_focus(), manager.disable_focus()
    rsx! { text { "{active_id:?}" } }
}
```

---

## Streams, window size, cursor, animation, and suspension

### Application exit, logging, and terminal suspension (`useApp`)

**Ink**

```tsx
const { exit, suspendTerminal } = useApp();

// Temporarily hand the terminal to an external program (e.g. $EDITOR):
await suspendTerminal(async () => {
    await runEditor();
});

// Or suspend manually:
const suspension = await suspendTerminal();
try {
    runEditorSync();
} finally {
    suspension.resume();
}

exit();
```

**`dioxus-ink`**

```rust
let app = use_app();

// Explicit logging without corrupting the live frame:
app.log("Saved checkpoint");
app.log_error("Warning: retrying");

// Synchronous suspension callback (returns a SuspendFuture):
app.suspend_terminal(|| run_editor_sync()).await?;

// Async suspension callback:
app.suspend_terminal_async(|| async { run_editor().await }).await?;

// Manual suspension handle (also restores automatically on Drop):
let suspension = app.suspend_terminal_manual().await?;
run_editor_sync();
suspension.resume()?;

// Exit with status code or error:
app.exit(Ok(0));
```

### Stdout, stderr, stdin, window size, cursor, and animation

**Ink**

```tsx
const { stdout, write } = useStdout();
const { write: writeErr } = useStderr();
const { isRawModeSupported, setRawMode } = useStdin();
const { columns, rows } = useWindowSize();
const { setCursorPosition } = useCursor();
const { frame, time, delta, reset } = useAnimation({ interval: 100, isActive: true });

setCursorPosition({ x: 4, y: 1 });
write('progress line\n');
```

**`dioxus-ink`**

```rust
use std::time::Duration;

let stdout = use_stdout();
let stderr = use_stderr();
let stdin = use_stdin();
let (columns, rows) = use_window_size();
let anim = use_animation(Duration::from_millis(100), true); // anim.frame, anim.time, anim.delta, anim.reset()

use_cursor(Some((4, 1))); // or use_cursor(None) to hide
stdout.write("progress line\n");
stderr.write("diagnostic\n");
if stdin.is_raw_mode_supported() {
    let _ = stdin.set_raw_mode(true);
}
```

---

## Measuring boxes (`measureElement` and `useBoxMetrics`)

**Ink**

```tsx
import { useRef, useEffect } from 'react';
import { Box, Text, measureElement, useBoxMetrics } from 'ink';

function MeasuredPanel() {
    const ref = useRef(null);
    const metrics = useBoxMetrics(ref);

    useEffect(() => {
        if (ref.current) {
            const { width, height } = measureElement(ref.current);
            // ...
        }
    });

    return (
        <Box ref={ref} borderStyle="single" padding={1}>
            <Text>{metrics.width}x{metrics.height}</Text>
        </Box>
    );
}
```

**`dioxus-ink`**

```rust
use dioxus_ink::prelude::*;

#[component]
fn MeasuredPanel() -> Element {
    let panel = use_box_ref();
    let metrics = use_box_metrics(panel);

    use_layout_effect(move || {
        let abs = measure_element(panel);
        let _ = (abs.width, abs.height);
    });

    let label = metrics
        .map(|m| format!("{}x{}", m.width, m.height))
        .unwrap_or_default();

    rsx! {
        row { box_ref: panel, border_style: "single", padding: 1,
            text { "{label}" }
        }
    }
}
```

---

## Concurrent updates

**Ink**

```tsx
import { useTransition, useDeferredValue, startTransition } from 'react';

const [isPending, start] = useTransition();
const deferredQuery = useDeferredValue(query);

start(() => setFilter(next));
startTransition(() => setFilter(next));
```

**`dioxus-ink`**

```rust
use dioxus_ink::prelude::*;

let (is_pending, transition) = use_transition();
let deferred_query = use_deferred_value(query());

transition.start(move || filter.set(next.clone()));
start_transition(move || filter.set(next));
```

Enable concurrent scheduling via `Options { concurrent: true, ..Options::default() }`.

---

## Accessibility (screen-reader mode)

**Ink**

```tsx
import { Box, Text, useIsScreenReaderEnabled } from 'ink';

function Toggle({ checked }: { checked: boolean }) {
    const reader = useIsScreenReaderEnabled();
    return (
        <Box
            aria-role="checkbox"
            aria-label="Enable notifications"
            aria-state={{ checked }}
        >
            <Text aria-hidden={reader}>{checked ? '[x]' : '[ ]'}</Text>
            <Text> Notifications</Text>
        </Box>
    );
}
```

**`dioxus-ink`**

```rust
use dioxus_ink::prelude::*;

#[component]
fn Toggle(checked: bool) -> Element {
    let reader = use_is_screen_reader_enabled();
    rsx! {
        row {
            aria_role: "checkbox",
            aria_label: "Enable notifications",
            aria_state: AriaState::default().checked(checked),
            text { aria_hidden: reader, if checked { "[x]" } else { "[ ]" } }
            text { " Notifications" }
        }
    }
}
```

`Options::default()` honors `INK_SCREEN_READER=true` just like Ink.

---

## Complete example: counter with static history

**Ink**

```tsx
import React, { useState } from 'react';
import { render, Box, Text, Spacer, Static, useApp, useInput, useWindowSize } from 'ink';

function Counter() {
    const { exit } = useApp();
    const [count, setCount] = useState(0);
    const { columns } = useWindowSize();

    useInput((input, key) => {
        if (input === 'q') exit();
        if (key.return) setCount(n => n + 1);
    });

    const completed = Array.from({ length: count }, (_, n) => n);

    return (
        <>
            <Static items={completed}>
                {n => <Text key={n}>Completed {n}</Text>}
            </Static>
            <Box flexDirection="column" borderStyle="round" paddingX={1}>
                <Box>
                    <Text bold color="green">Count {count}</Text>
                    <Spacer />
                    <Text>{columns} cols</Text>
                </Box>
                <Text dimColor>Enter to count, q to quit</Text>
            </Box>
        </>
    );
}

render(<Counter />);
```

**`dioxus-ink`** (see [examples/counter.rs](examples/counter.rs))

```rust
use dioxus_ink::prelude::*;

#[component]
fn Counter() -> Element {
    let app = use_app();
    let mut count = use_signal(|| 0);
    use_input(true, move |key| {
        if key.kind != KeyKind::Release {
            match key.code {
                KeyCode::Char('q') => app.exit(Ok(0)),
                KeyCode::Enter => count += 1,
                _ => {}
            }
        }
    });
    let (columns, _) = use_window_size();
    rsx! {
        permanent {
            for n in 0..count() { text { key: "{n}", "Completed {n}" } }
        }
        column { border_style: "round", padding_x: 1,
            row {
                text { bold: true, color: "green", "Count {count}" }
                spacer {}
                text { "{columns} cols" }
            }
            text { dim_color: true, "Enter to count, q to quit" }
        }
    }
}

fn main() -> std::io::Result<()> {
    run(Counter)?;
    Ok(())
}
```

---

## Key differences to keep in mind

- **Element names and casing**: RSX tags are lowercase (`row`, `column`, `text`, `spacer`, `newline`, `transform`, `permanent`) and attributes use `snake_case` (`border_style`, `padding_x`, `dim_color`, `aria_label`).
- **`row` and `column` instead of `<Box>`**: `row` defaults to `flex_direction: "row"` and `column` defaults to `flex_direction: "column"`.
- **Explicit logging**: Rust has no monkey-patched global `console`, so route log lines through `use_app().log(...)` / `use_app().log_error(...)` or the console helper functions (`console_log`, `console_info`, `console_warn`, `console_error`, `console_debug`, `with_console_sink`).
- **Typed exit values**: `app.exit(Ok(0))` / `app.exit(Err(io::Error::other("...")))` carries an `io::Result<i32>` (or structured `ExitResult`) instead of throwing arbitrary JS values.
- **Zero Ratatui exposure**: Terminal I/O and layout backends remain private; user components depend only on `dioxus_ink::prelude::*`.
