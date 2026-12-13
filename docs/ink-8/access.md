# Accessibility

[Inventory and key](README.md) · [Bundled cases](cases.md) · [Headless comparisons](observations.md)

Reader output follows a separate traversal. It can replace visible content with a label, suppress hidden subtrees and announce roles and state. Only the checkbox example has a direct paired comparison. Rust accepts strings for roles and state.

Rust sources include [output.rs](../../src/output.rs), [runtime.rs](../../src/runtime.rs), [style.rs](../../src/style.rs).

- [Reader mode and content](#reader-mode-and-content)
- [Roles](#roles)
- [States](#states)
- [Reading order and output](#reading-order-and-output)

## Reader mode and content

Ink 8.0.0 · [hooks/use-is-screen-reader-enabled.js](https://unpkg.com/ink@8.0.0/build/hooks/use-is-screen-reader-enabled.js) · [components/Box.js](https://unpkg.com/ink@8.0.0/build/components/Box.js) · [components/Text.js](https://unpkg.com/ink@8.0.0/build/components/Text.js) · [components/Transform.js](https://unpkg.com/ink@8.0.0/build/components/Transform.js) · [ink.js](https://unpkg.com/ink@8.0.0/build/ink.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `useIsScreenReaderEnabled` | Read the effective screen-reader setting from context. | `use_is_screen_reader_enabled` returns App’s flag. | Mapped | [accessibility](cases.md#accessibility) |
| `INK_SCREEN_READER` | The literal value true enables the reader unless overridden at render. | `Options::default()` reads the exact value `true`. An explicit `screen_reader` setting takes precedence. | Mapped | [reader-mode](cases.md#reader-mode) |
| `Box.aria-label` | A nonempty label replaces the spoken subtree while preserving role and state. | Nonempty `aria_label` replaces child components while retaining the role and state. An empty label keeps the children. | Mapped | [labels](cases.md#labels) |
| `Box.aria-hidden` | Omit the subtree in reader mode. Otherwise render it normally. | `aria_hidden` suppresses child components, input handlers and permanent groups in reader mode. | Mapped | [labels](cases.md#labels) |
| `Text.aria-label` | Speak a nonempty label instead of child text. | An empty `aria_label` keeps the child text. A nonempty label replaces its descendants. | Mapped | [labels](cases.md#labels), [accessibility](cases.md#accessibility) |
| `Text.aria-hidden` | Omit the text in reader mode. Default false. | `aria_hidden` skips the description. | Mapped | [accessibility](cases.md#accessibility) |
| `Transform.accessibilityLabel` | Use a supplied label, otherwise read children without applying the visual transform. | An explicit `aria_label` on transform replaces the child text even when empty. Reader layout skips `transform_line`. | Mapped | [labels](cases.md#labels) |
| `Box.aria-role` | Prefix the role unless it matches the direct parent’s role. | `aria_role` takes a string and describe suppresses adjacent repeated roles. | Mapped | [accessibility](cases.md#accessibility), [roles](cases.md#roles) |
| `Box.aria-state` | Format truthy fields in object order, comma-separated in parentheses after any role. | `AriaState` preserves insertion order and omits false fields. The preformatted string form is also accepted. | Mapped | [accessibility](cases.md#accessibility), [states](cases.md#states) |

## Roles

Ink 8.0.0 · [components/Box.js](https://unpkg.com/ink@8.0.0/build/components/Box.js) · [render-node-to-output.js](https://unpkg.com/ink@8.0.0/build/render-node-to-output.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `Box.aria-role.button` | Announce button before content. | `aria_role` = "button". | Mapped | [roles](cases.md#roles) |
| `Box.aria-role.checkbox` | Announce checkbox before content. | `aria_role` = "checkbox". | Mapped | [accessibility](cases.md#accessibility), [roles](cases.md#roles) |
| `Box.aria-role.combobox` | Announce combobox before content. | `aria_role` = "combobox". | Mapped | [roles](cases.md#roles) |
| `Box.aria-role.list` | Announce list before content. | `aria_role` = "list". | Mapped | [roles](cases.md#roles) |
| `Box.aria-role.listbox` | Announce listbox before content. | `aria_role` = "listbox". | Mapped | [roles](cases.md#roles) |
| `Box.aria-role.listitem` | Announce listitem before content. | `aria_role` = "listitem". | Mapped | [roles](cases.md#roles) |
| `Box.aria-role.menu` | Announce menu before content. | `aria_role` = "menu". | Mapped | [roles](cases.md#roles) |
| `Box.aria-role.menuitem` | Announce menuitem before content. | `aria_role` = "menuitem". | Mapped | [roles](cases.md#roles) |
| `Box.aria-role.option` | Announce option before content. | `aria_role` = "option". | Mapped | [roles](cases.md#roles) |
| `Box.aria-role.progressbar` | Announce progressbar before content. | `aria_role` = "progressbar". | Mapped | [roles](cases.md#roles) |
| `Box.aria-role.radio` | Announce radio before content. | `aria_role` = "radio". | Mapped | [roles](cases.md#roles) |
| `Box.aria-role.radiogroup` | Announce radiogroup before content. | `aria_role` = "radiogroup". | Mapped | [roles](cases.md#roles) |
| `Box.aria-role.tab` | Announce tab before content. | `aria_role` = "tab". | Mapped | [roles](cases.md#roles) |
| `Box.aria-role.tablist` | Announce tablist before content. | `aria_role` = "tablist". | Mapped | [roles](cases.md#roles) |
| `Box.aria-role.table` | Announce table before content. | `aria_role` = "table". | Mapped | [roles](cases.md#roles) |
| `Box.aria-role.textbox` | Announce textbox before content. | `aria_role` = "textbox". | Mapped | [roles](cases.md#roles) |
| `Box.aria-role.timer` | Announce timer before content. | `aria_role` = "timer". | Mapped | [roles](cases.md#roles) |
| `Box.aria-role.toolbar` | Announce toolbar before content. | `aria_role` = "toolbar". | Mapped | [roles](cases.md#roles) |

## States

Ink 8.0.0 · [components/Box.js](https://unpkg.com/ink@8.0.0/build/components/Box.js) · [render-node-to-output.js](https://unpkg.com/ink@8.0.0/build/render-node-to-output.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `Box.aria-state.busy` | Include busy when true. | Pass a boolean with `AriaState::busy`. | Mapped | [states](cases.md#states) |
| `Box.aria-state.checked` | Include checked when true. | Pass a boolean with `AriaState::checked`. | Mapped | [accessibility](cases.md#accessibility), [states](cases.md#states) |
| `Box.aria-state.disabled` | Include disabled when true. | Pass a boolean with `AriaState::disabled`. | Mapped | [states](cases.md#states) |
| `Box.aria-state.expanded` | Include expanded when true. | Pass a boolean with `AriaState::expanded`. | Mapped | [states](cases.md#states) |
| `Box.aria-state.multiline` | Include multiline when true. | Pass a boolean with `AriaState::multiline`. | Mapped | [states](cases.md#states) |
| `Box.aria-state.multiselectable` | Include multiselectable when true. | Pass a boolean with `AriaState::multiselectable`. | Mapped | [states](cases.md#states) |
| `Box.aria-state.readonly` | Include readonly when true. | Pass a boolean with `AriaState::readonly`. | Mapped | [states](cases.md#states) |
| `Box.aria-state.required` | Include required when true. | Pass a boolean with `AriaState::required`. | Mapped | [states](cases.md#states) |
| `Box.aria-state.selected` | Include selected when true. | Pass a boolean with `AriaState::selected`. | Mapped | [states](cases.md#states) |

## Reading order and output

Ink 8.0.0 · [render-node-to-output.js](https://unpkg.com/ink@8.0.0/build/render-node-to-output.js) · [renderer.js](https://unpkg.com/ink@8.0.0/build/renderer.js) · [ink.js](https://unpkg.com/ink@8.0.0/build/ink.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `Reader.row` | Separate visible row children with spaces. | describe joins nonempty child descriptions with spaces. | Mapped | [reader-order](cases.md#reader-order) |
| `Reader.column` | Separate column and root items with line breaks. | describe and spoken join vertical siblings with newlines. | Mapped | [reader-order](cases.md#reader-order) |
| `Reader.reverse` | Reverse children for row-reverse and column-reverse. | describe reverses the collected children. | Mapped | [reader-order](cases.md#reader-order) |
| `Reader.inline` | Concatenate inline spans. Omit layout decoration and text styling. | describe concatenates text and transform children without ANSI decoration. | Mapped | [accessibility](cases.md#accessibility) |
| `Reader.hidden` | Skip display-none elements and hidden ancestors of static content. | describe, groups and permanent commits skip hidden subtrees and reset static progress across `aria_hidden` toggles. | Mapped | [reader-order](cases.md#reader-order) |
| `Reader.static` | Announce new static content separately ahead of live content. | `Output::draw` describes pending item IDs separately using the permanent group’s flex direction. | Mapped | [reader-order](cases.md#reader-order) |
| `Reader.interactive` | Wrap by terminal width, avoid duplicate announcements and use reader-specific cursor behavior. | Wrap spoken rows at the current width and compare the result before announcing. Cursor requests leave the reader position unchanged. | Mapped | [reader-live](cases.md#reader-live) |
| `Reader.throttle` | Disable normal frame throttling for reader output. | The frame scheduler bypasses `max_fps` for spoken updates. | Mapped | [reader-live](cases.md#reader-live) |
