# Input, focus and Kitty keyboard

[Inventory and key](README.md) · [Bundled cases](cases.md) · [Headless comparisons](observations.md)

The terminal reader decodes keystrokes, then `Renderer::input` applies the exit policy and routes events. A host that calls `dispatch_input` directly supplies its own exit policy. A passing decoded-event test leaves terminal byte parsing untested.

Rust sources include [input.rs](../../src/input.rs), [runtime.rs](../../src/runtime.rs), [output.rs](../../src/output.rs).

- [Input subscriptions and decoding](#input-subscriptions-and-decoding)
- [Key fields](#key-fields)
- [Paste](#paste)
- [Focus and traversal](#focus-and-traversal)
- [Kitty keyboard negotiation](#kitty-keyboard-negotiation)
- [Kitty modifier masks](#kitty-modifier-masks)

## Input subscriptions and decoding

Ink 8.0.0 · [hooks/use-input.js](https://unpkg.com/ink@8.0.0/build/hooks/use-input.js) · [components/App.js](https://unpkg.com/ink@8.0.0/build/components/App.js) · [input-parser.js](https://unpkg.com/ink@8.0.0/build/input-parser.js) · [parse-keypress.js](https://unpkg.com/ink@8.0.0/build/parse-keypress.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `useInput` | Subscribe to keyboard input and release the listener on unmount. | `use_input`(active, handler) with `use_drop` cleanup. | Mapped | [keys](cases.md#keys), [tty](cases.md#tty) |
| `useInput.inputHandler` | Deliver input text and a Key object together. Use the latest handler after rerenders. | `use_input_with_text` delivers `(&str, Key)` and `Key.input` carries logical text; `use_callback` runs the latest handler in place after rerenders. | Mapped | [keys](cases.md#keys), [input-keys](cases.md#input-keys) |
| `useInput.input` | Printable text can contain several characters. Functional keys commonly supply an empty string. | `Key.input` and `use_input_with_text` deliver single, multicharacter and Kitty text runs while nonprinting keys supply `""`. | Mapped | [keys](cases.md#keys), [input-keys](cases.md#input-keys) |
| `useInput.key` | Attach booleans and optional event type to each event. | Key has a KeyCode, KeyKind and modifier fields. | Mapped | [keys](cases.md#keys) |
| `useInput.isActive` | Default true. Inactive subscriptions receive nothing and release raw mode. | `InputOptions` defaults to active; `use_input` and `use_input_with_text` accept `bool` or `InputOptions`, suppress inactive delivery and balance raw mode through `use_stdin`. | Mapped | [keys](cases.md#keys), [input-listeners](cases.md#input-listeners) |
| `useInput.order` | Dispatch to all active handlers in subscription order, including nested components. | Active subscriptions order children before ancestors per commit, preserve order across callback replacements and keyed reorders, and append reactivations and later mounts. | Mapped | [input-listeners](cases.md#input-listeners) |
| `useInput.priority` | Apply discrete event priority to keyboard updates. | `EventPriority`, `current_update_priority` and `discrete_updates` give `use_input`, `use_input_with_text`, `use_paste`, `Renderer::input` and `Renderer::read_input` discrete priority ahead of deferred commits. | Mapped | [input-priority](cases.md#input-priority) |
| `useInput.ctrlC` | Intercept Ctrl+C presses and repeats by default. Allow releases and opt-out. | `Renderer::input` skips listeners on intercepted events. Direct `dispatch_input` bypasses the policy. | Mapped | [keys](cases.md#keys), [tty](cases.md#tty) |
| `useInput.control` | Convert Ctrl+letter and Ctrl+Space to their logical text with ctrl set. | Decoded legacy and Kitty Ctrl+Space (`" "`) and Ctrl+letter/punctuation events set `Key.ctrl` with their logical `Key.input`. | Mapped | [keys](cases.md#keys), [input-keys](cases.md#input-keys) |
| `useInput.chunks` | Split repeated backspaces and Ctrl+C out of plain text chunks. Preserve ordinary runs. | `read_input` reads raw chunks, splits DEL, BS and Ctrl+C, and preserves ordinary runs in `KeyCode::Text`. | Mapped | [input-chunks](cases.md#input-chunks) |
| `useInput.escapeSequences` | Parse legacy CSI and SS3 key sequences including modified keys. | `InputParser` and `decode_event` parse legacy CSI, SS3, rxvt, double-ESC and Kitty sequences on raw reads. | Mapped | [input-chunks](cases.md#input-chunks), [tty](cases.md#tty) |
| `useInput.incomplete` | Buffer split escapes and eventually flush an isolated or partial escape. | `InputParser` buffers partial CSI, SS3 and paste sequences across reads and flushes pending escapes after 20 ms via `tick`. | Mapped | [input-chunks](cases.md#input-chunks) |
| `useInput.replies` | Consume keyboard queries and discard unsupported complete terminal replies. | `decode_event` consumes Kitty query replies and discards unsupported complete CSI and SS3 terminal replies. | Mapped | [input-chunks](cases.md#input-chunks) |
| `useInput.functional` | Nonprinting keys can signal an event with no printable input. | Legacy, Kitty and terminal functional keys deliver `""` in `Key.input` without dropping nonprinting events. | Mapped | [input-keys](cases.md#input-keys) |

## Key fields

Ink 8.0.0 · [hooks/use-input.js](https://unpkg.com/ink@8.0.0/build/hooks/use-input.js) · [parse-keypress.js](https://unpkg.com/ink@8.0.0/build/parse-keypress.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `Key.upArrow` | True for Up. | `KeyCode::Up`. | Mapped | [input-keys](cases.md#input-keys) |
| `Key.downArrow` | True for Down. | `KeyCode::Down`. | Mapped | [input-keys](cases.md#input-keys) |
| `Key.leftArrow` | True for Left. | `KeyCode::Left`. | Mapped | [input-keys](cases.md#input-keys) |
| `Key.rightArrow` | True for Right. | `KeyCode::Right`. | Mapped | [input-keys](cases.md#input-keys) |
| `Key.pageDown` | True for PageDown. | `KeyCode::PageDown`. | Mapped | [input-keys](cases.md#input-keys) |
| `Key.pageUp` | True for PageUp. | `KeyCode::PageUp`. | Mapped | [input-keys](cases.md#input-keys) |
| `Key.home` | True for Home. | `KeyCode::Home`. | Mapped | [input-keys](cases.md#input-keys) |
| `Key.end` | True for End. | `KeyCode::End`. | Mapped | [input-keys](cases.md#input-keys) |
| `Key.return` | True for Enter. | `KeyCode::Enter`. | Mapped | [tty](cases.md#tty) |
| `Key.escape` | True for Escape. | `KeyCode::Escape`. | Mapped | [input-keys](cases.md#input-keys) |
| `Key.tab` | True for Tab including Shift+Tab. | `KeyCode::Tab`. | Mapped | [focus](cases.md#focus) |
| `Key.backspace` | True for Backspace. | `KeyCode::Backspace`. | Mapped | [input-keys](cases.md#input-keys) |
| `Key.delete` | True for Delete. | `KeyCode::Delete`. | Mapped | [input-keys](cases.md#input-keys) |
| `Key.ctrl` | Control modifier. | Key.ctrl. | Mapped | [keys](cases.md#keys), [tty](cases.md#tty) |
| `Key.shift` | Shift modifier, also inferred for single uppercase ASCII input outside Kitty. | `Key.shift` uses terminal modifiers, BackTab and single uppercase ASCII inference outside Kitty. | Mapped | [keys](cases.md#keys), [input-keys](cases.md#input-keys) |
| `Key.meta` | Alt or Meta, including escape-prefixed printable keys. | `Key.meta` combines Alt, Meta, ESC-prefixed printable keys and double-ESC sequences. | Mapped | [kitty-events](cases.md#kitty-events) |
| `Key.super` | Super modifier, false by default. | `Key.super_key`, false for legacy events and decoded from Kitty Super bit 8. | Mapped | [kitty-events](cases.md#kitty-events) |
| `Key.hyper` | Hyper modifier, false by default. | `Key.hyper`, false for legacy events and decoded from Kitty Hyper bit 16. | Mapped | [kitty-events](cases.md#kitty-events) |
| `Key.capsLock` | Caps Lock state, false when absent. | `Key.caps_lock` from terminal and Kitty Caps Lock bit 64, false when absent. | Mapped | [kitty-events](cases.md#kitty-events) |
| `Key.numLock` | Num Lock state, false when absent. | `Key.num_lock` from terminal and Kitty Num Lock bit 128, false when absent. | Mapped | [kitty-events](cases.md#kitty-events) |
| `Key.eventType` | Optional phase. Legacy events can omit it. | `Key.event_type` is `Option<KeyKind>`, omitting the phase for legacy events while `Key.kind` defaults to `Press`. | Mapped | [keys](cases.md#keys), [input-keys](cases.md#input-keys) |
| `Key.eventType.press` | Key down. | `KeyKind::Press`, also the default. | Mapped | [keys](cases.md#keys) |
| `Key.eventType.repeat` | Held key repeat. | `KeyKind::Repeat`. | Mapped | [keys](cases.md#keys), [tty](cases.md#tty) |
| `Key.eventType.release` | Key up. Do not trigger Ctrl+C exit or focus traversal. | `KeyKind::Release`. | Mapped | [keys](cases.md#keys), [tty](cases.md#tty) |

## Paste

Ink 8.0.0 · [hooks/use-paste.js](https://unpkg.com/ink@8.0.0/build/hooks/use-paste.js) · [components/App.js](https://unpkg.com/ink@8.0.0/build/components/App.js) · [input-parser.js](https://unpkg.com/ink@8.0.0/build/input-parser.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `usePaste` | Separate bracketed paste from ordinary keyboard input. | `use_paste`(active, handler). | Mapped | [keys](cases.md#keys), [tty](cases.md#tty) |
| `usePaste.handler` | Receive the entire payload including embedded newlines as one string. | `Input::Paste`(String) delivered to active paste callbacks. | Mapped | [keys](cases.md#keys), [tty](cases.md#tty) |
| `usePaste.isActive` | Default true. Only active listeners request raw and bracketed modes. | `InputOptions` defaults to active; `use_paste` accepts `bool` or `InputOptions`, balances raw mode via `use_stdin` and toggles bracketed mode while active on a TTY. | Mapped | [paste](cases.md#paste) |
| `usePaste.lifecycle` | Enable on the first subscriber, disable on the last and restore after suspension. | `Output::set_paste` enables `\x1b[?2004h` on TTY stdout for the first active subscriber, disables `\x1b[?2004l` on the last or unmount, and suspends/restores both raw and bracketed modes. | Mapped | [paste](cases.md#paste) |
| `usePaste.fragments` | Collect a paste across reads. Treat control sequences inside it as literal text. | `InputParser` buffers fragmented `\x1b[200~`/`\x1b[201~` markers across reads without triggering the 20 ms escape flush and preserves embedded controls literally. | Mapped | [paste](cases.md#paste) |
| `usePaste.fallback` | If no paste handler listens, route bracketed text through the input channel. | `resolve_event` and `FocusManager::dispatch` decode unhandled `Input::Paste` payloads through `decode_key` for Ctrl+C exit, focus navigation and `use_input`. | Mapped | [paste](cases.md#paste) |

## Focus and traversal

Ink 8.0.0 · [hooks/use-focus.js](https://unpkg.com/ink@8.0.0/build/hooks/use-focus.js) · [hooks/use-focus-manager.js](https://unpkg.com/ink@8.0.0/build/hooks/use-focus-manager.js) · [components/App.js](https://unpkg.com/ink@8.0.0/build/components/App.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `useFocus` | Register a focusable component. Only request raw mode when supported and active. | `use_focus` registers the target with `FocusOptions` and balances raw mode requests through `use_stdin` only when supported and active. | Mapped | [focus](cases.md#focus), [focus-identity](cases.md#focus-identity) |
| `useFocus.id` | Optional unique ID. Generate a stable ID when omitted. | `FocusOptions.id` is optional; omitting it generates a stable per-hook ID preserved across rerenders, reorders and explicit-ID toggles. | Mapped | [focus](cases.md#focus), [focus-identity](cases.md#focus-identity) |
| `useFocus.autoFocus` | Default false. On registration, claim focus if enabled and no target holds it. | `FocusOptions.auto_focus` defaults to false, claims focus on registration without re-running on reactivation, and re-registers when toggled. | Mapped | [focus](cases.md#focus), [focus-identity](cases.md#focus-identity) |
| `useFocus.isActive` | Default true. Disabled entries are skipped and lose focus. | active gates the registration. reconcile clears invalid IDs. | Mapped | [focus](cases.md#focus) |
| `useFocus.isFocused` | Reactively report whether the current ID is focused. | `Focus.is_focused` reactively reports whether this target holds focus. | Mapped | [focus-identity](cases.md#focus-identity) |
| `useFocus.focus` | Focus another active target by ID. | `Focus::focus` focuses another active target by explicit or generated ID. | Mapped | [focus-identity](cases.md#focus-identity) |
| `useFocus.order` | Registration order survives reordering keyed components. Avoid duplicate traversal of the same ID. | Stable tokens preserve order across keyed reorders, child-before-parent mount ordering applies per commit, and duplicate IDs traverse once. | Mapped | [focus-identity](cases.md#focus-identity) |
| `useFocus.removal` | Unmounting a focused component clears its ID. | `use_drop` unregisters and reconciles. | Mapped | [focus](cases.md#focus) |
| `useFocusManager` | Access focus state and commands for the app. | `use_focus_manager` returns a root-scoped FocusManager. | Mapped | [focus](cases.md#focus) |
| `useFocusManager.enableFocus` | Allow keyboard traversal again. | `set_enabled`(true). | Mapped | [focus](cases.md#focus) |
| `useFocusManager.disableFocus` | Clear active focus and stop keyboard traversal. | `disable_focus` / `set_enabled(false)` clears active focus and blocks keyboard Tab and Escape without blocking programmatic focus calls. | Mapped | [focus](cases.md#focus), [focus-navigation](cases.md#focus-navigation) |
| `useFocusManager.focusNext` | Advance, wrapping to the first active target. | `focus_next` advances across active entries with wraparound and works even while keyboard traversal is disabled. | Mapped | [focus-navigation](cases.md#focus-navigation) |
| `useFocusManager.focusPrevious` | Move back, wrapping to the last active target. | `focus_previous` moves backward across active entries with wraparound and works even while keyboard traversal is disabled. | Mapped | [focus-navigation](cases.md#focus-navigation) |
| `useFocusManager.focus` | Choose an existing active ID. Ignore missing and inactive targets. | `focus` selects an active target, ignores missing or inactive IDs, and works even while keyboard traversal is disabled. | Mapped | [focus](cases.md#focus), [focus-navigation](cases.md#focus-navigation) |
| `useFocusManager.activeId` | Expose the active ID or undefined. | `focused_id` returns `Option<String>`. | Mapped | [focus](cases.md#focus) |
| `useFocusManager.tab` | Tab advances, Shift+Tab reverses. Ignore other modifiers and releases. | FocusManager dispatches both directions before key callbacks. | Mapped | [focus](cases.md#focus) |
| `useFocusManager.escape` | Unmodified Escape clears focus, except releases. | `handle_key` clears focus on unmodified Escape press or repeat only while keyboard focus is enabled, ignoring releases and modifiers. | Mapped | [focus-navigation](cases.md#focus-navigation) |

## Kitty keyboard negotiation

Ink 8.0.0 · [kitty-keyboard.js](https://unpkg.com/ink@8.0.0/build/kitty-keyboard.js) · [ink.js](https://unpkg.com/ink@8.0.0/build/ink.js) · [parse-keypress.js](https://unpkg.com/ink@8.0.0/build/parse-keypress.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `KittyKeyboardOptions.mode` | Omitting kittyKeyboard opts out. Passing an object defaults its mode to auto. | `Options.kitty_keyboard` defaults to false; `KittyKeyboardOptions::default()` and `Options.kitty_mode` default to `KittyKeyboardMode::Auto`. | Mapped | [kitty-mode](cases.md#kitty-mode) |
| `KittyKeyboardOptions.mode.auto` | Require interactive input and output TTYs. Query support, allow 200 ms, cancel on suspend or teardown. | `KittyKeyboardMode::Auto` requires interactive TTY streams, queries with `CSI ? u`, waits 200 ms for a `CSI ? <n> u` reply, and cancels pending probes on suspend or unmount. | Mapped | [kitty-mode](cases.md#kitty-mode) |
| `KittyKeyboardOptions.mode.enabled` | Force the requested flags when both streams are TTYs, even in CI. | `KittyKeyboardMode::Enabled` pushes the selected flags at mount and pops on unmount whenever both streams are TTYs, including non-interactive CI runs. | Mapped | [kitty](cases.md#kitty), [kitty-mode](cases.md#kitty-mode) |
| `KittyKeyboardOptions.mode.disabled` | Skip protocol setup. | Leave `kitty_keyboard` false. | Mapped | [tty](cases.md#tty) |
| `KittyKeyboardOptions.flags` | OR named flags together. Default to disambiguateEscapeCodes alone. | Combine `KittyFlags` in `Options.kitty_flags` with `union`. The default is bit 1. An explicit empty selection emits zero. | Mapped | [kitty](cases.md#kitty) |
| `KittyKeyboardOptions.restore` | Pop on suspension or shutdown. Restore negotiated flags on resume. | Output pushes the selected mask, pops on suspend or finish, and reuses the mask on resume. The paired case checks normal teardown. | Mapped | [kitty](cases.md#kitty) |
| `kittyFlags` | Export named protocol flag masks. KittyFlagName is their key union. | `KittyFlags` exposes five typed masks. `wire_bits()` includes the all-key bit when associated text is selected. | Mapped | [kitty](cases.md#kitty) |
| `kittyFlags.disambiguateEscapeCodes` | Bit 1 disambiguates escape sequences. | `KittyFlags::DISAMBIGUATE_ESCAPE_CODES`. | Mapped | [kitty](cases.md#kitty) |
| `kittyFlags.reportEventTypes` | Bit 2 requests press, repeat and release. | `KittyFlags::REPORT_EVENT_TYPES` selects bit 2 and `Key.event_type` preserves `Option<KeyKind>` for press, repeat, release and omitted legacy phases. | Mapped | [kitty](cases.md#kitty), [keys](cases.md#keys), [kitty-events](cases.md#kitty-events) |
| `kittyFlags.reportAlternateKeys` | Bit 4 requests alternate key codes. | `KittyFlags::REPORT_ALTERNATE_KEYS` selects bit 4 and decoded `Key` preserves `shifted_key` and `base_layout_key`. | Mapped | [kitty](cases.md#kitty), [kitty-events](cases.md#kitty-events) |
| `kittyFlags.reportAllKeysAsEscapeCodes` | Bit 8 requests escape encoding for all keys. | `KittyFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES`. | Mapped | [kitty](cases.md#kitty) |
| `kittyFlags.reportAssociatedText` | Bit 16 requests associated text and implies bit 8. | `KittyFlags::REPORT_ASSOCIATED_TEXT` enables bit 8 and decodes single and multi-code-point associated text into `Key.input` and `use_input_with_text`. | Mapped | [kitty](cases.md#kitty), [kitty-events](cases.md#kitty-events) |
| `kittyModifiers` | Export modifier bit masks. Subtract one from the wire value before testing bits. | `KittyModifiers::from_parameter` accepts wire values from 1 through 256 and subtracts one. | Mapped | [kitty](cases.md#kitty) |

## Kitty modifier masks

Ink 8.0.0 · [kitty-keyboard.js](https://unpkg.com/ink@8.0.0/build/kitty-keyboard.js) · [parse-keypress.js](https://unpkg.com/ink@8.0.0/build/parse-keypress.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `kittyModifiers.shift` | Bit 1 represents shift. | `KittyModifiers::SHIFT`. | Mapped | [kitty](cases.md#kitty) |
| `kittyModifiers.alt` | Bit 2 represents alt. | `KittyModifiers::ALT`. | Mapped | [kitty](cases.md#kitty) |
| `kittyModifiers.ctrl` | Bit 4 represents ctrl. | `KittyModifiers::CTRL`. | Mapped | [kitty](cases.md#kitty), [keys](cases.md#keys) |
| `kittyModifiers.super` | Bit 8 represents super. | `KittyModifiers::SUPER`. | Mapped | [kitty](cases.md#kitty) |
| `kittyModifiers.hyper` | Bit 16 represents hyper. | `KittyModifiers::HYPER`. | Mapped | [kitty](cases.md#kitty) |
| `kittyModifiers.meta` | Bit 32 represents meta. | `KittyModifiers::META`. | Mapped | [kitty](cases.md#kitty) |
| `kittyModifiers.capsLock` | Bit 64 represents capsLock. | `KittyModifiers::CAPS_LOCK`. | Mapped | [kitty](cases.md#kitty) |
| `kittyModifiers.numLock` | Bit 128 represents numLock. | `KittyModifiers::NUM_LOCK`. | Mapped | [kitty](cases.md#kitty) |
