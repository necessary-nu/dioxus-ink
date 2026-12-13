# Dioxus terminal renderer

## Terminal elements

> [spec:dtui:req:elements.rsx]
> A component importing only `dioxus_tui::prelude::*` MUST be able to nest
> `row`, `column`, and `text` in RSX and interpolate a signal into text.
> The Dioxus mutation stream MUST preserve the element names and child order
> and patch the text in place when only the signal value changes.
> The crate MUST work with Dioxus HTML disabled and expose no Ratatui types.

## Retained tree

> [spec:dtui:req:tree.mutations]
> Applying Dioxus mutations to the retained terminal tree MUST produce the
> same visible structure as a fresh mount after insertions, moves, removals,
> replacements, and attribute updates. Surviving keyed children MUST retain
> their identities across reordering.

## Layout

> [spec:dtui:req:layout.cells]
> At a given viewport size the renderer MUST reproduce Ink's box and text
> geometry in terminal cells, including wrapping, clipping and measurement.
> Combining marks MUST stay with their base character and a clipped wide
> character MUST NOT overwrite an adjacent cell.

## Input and focus

> [spec:dtui:req:input.focus]
> Active input and paste handlers MUST receive the matching events in order.
> Focus navigation MUST skip inactive or removed targets, support forward and
> reverse traversal, and expose the focused ID to the application.

## Terminal output

> [spec:dtui:req:output.inline]
> Inline rendering MUST preserve scrollback, emit each newly committed static
> item once, and replace the live frame on updates and resize. Unmounting
> MUST restore the terminal modes and cursor state owned by the renderer.

## Compatibility

> [spec:dtui:req:parity.ink]
> The compatibility suite MUST map every public Ink 8.0.0 capability in the
> [parity target](../../README.md#what-parity-means) to a Dioxus example and
> a reproducible comparison. A missing equivalent or a difference in observable
> behavior MUST keep the parity check from passing.
