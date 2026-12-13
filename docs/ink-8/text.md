# Text, color and composition

[Inventory and key](README.md) · [Bundled cases](cases.md) · [Headless comparisons](observations.md)

`Text`, `Newline`, `Spacer`, `Transform` and `Static` compose terminal content. [Accessibility](access.md) covers the alternative text and visibility properties. The color names and formats also apply to box backgrounds and border colors. [Layout](layout.md) lists the shared `Static.style` fields.

Rust sources include [lib.rs](../../src/lib.rs), [text.rs](../../src/text.rs), [frame.rs](../../src/frame.rs), [ansi.rs](../../src/ansi.rs), [output.rs](../../src/output.rs), [layout.rs](../../src/layout.rs).

- [Inline content and styles](#inline-content-and-styles)
- [Line breaking and width](#line-breaking-and-width)
- [Color syntax and terminal escapes](#color-syntax-and-terminal-escapes)
- [Spacing and transformation](#spacing-and-transformation)
- [Permanent output](#permanent-output)
- [Static styling and visibility](#static-styling-and-visibility)

## Inline content and styles

Ink 8.0.0 · [components/Text.js](https://unpkg.com/ink@8.0.0/build/components/Text.js) · [squash-text-nodes.js](https://unpkg.com/ink@8.0.0/build/squash-text-nodes.js) · [reconciler.js](https://unpkg.com/ink@8.0.0/build/reconciler.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `Text` | Inline text block with shrink enabled and no growth. | text creates one measured run with nested spans. | Mapped | [components](cases.md#components), [spans](cases.md#spans) |
| `Text.children` | Strings, numbers and nested inline components. Null or undefined can omit the whole Text. | RSX formats numeric values and flattens nested spans. A childless text element is omitted. An explicit empty string keeps its place between siblings. | Mapped | [children](cases.md#children), [components](cases.md#components), [S110](observations.md#s110), [S118](observations.md#s118) |
| `Text.nesting` | Nested Text inherits styles and restores its parent’s styles on exit. | `TextStyle::inherit` and flatten track span boundaries. | Mapped | [spans](cases.md#spans) |
| `Text.constraints` | Reject nonempty raw strings outside Text and boxes inside Text. | `try_render_to_string`, `TerminalTree::try_layout` and the live renderer return invalid-input errors for misplaced children. | Mapped | [children](cases.md#children) |
| `Text.color` | Set the foreground for a span. Unset keeps the surrounding color. | `color` sets the foreground for styled cells and forced-color strings. | Mapped | [spans](cases.md#spans), [S120](observations.md#s120) |
| `Text.backgroundColor` | Explicit background overrides the nearest Text or Box background. | `background_color` on text and inherited frame styling. | Mapped | [spans](cases.md#spans) |
| `Text.dimColor` | Lower intensity, off by default. | `dim_color` sets SGR 2. | Mapped | [spans](cases.md#spans) |
| `Text.bold` | Increased intensity, off by default. | bold sets SGR 1. | Mapped | [spans](cases.md#spans) |
| `Text.italic` | Italic face, off by default. | italic sets SGR 3. | Mapped | [spans](cases.md#spans) |
| `Text.underline` | Underline, off by default. | underline sets SGR 4. | Mapped | [spans](cases.md#spans) |
| `Text.strikethrough` | Strike out, off by default. | strikethrough sets SGR 9. | Mapped | [spans](cases.md#spans) |
| `Text.inverse` | Swap foreground and background, off by default. | inverse sets SGR 7. | Mapped | [spans](cases.md#spans) |

## Line breaking and width

Ink 8.0.0 · [components/Text.js](https://unpkg.com/ink@8.0.0/build/components/Text.js) · [wrap-text.js](https://unpkg.com/ink@8.0.0/build/wrap-text.js) · [measure-text.js](https://unpkg.com/ink@8.0.0/build/measure-text.js) · [output.js](https://unpkg.com/ink@8.0.0/build/output.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `Text.wrap` | Select the outer text run’s overflow algorithm. Default wrap. | wrap on the measured text element. Nested styles share its line breaks. | Mapped | [S117](observations.md#s117) |
| `Text.wrap.wrap` | Prefer words, split long words, preserve spaces during wrapping. | wrap with word boundary handling. | Mapped | [wrap](cases.md#wrap), [S096](observations.md#s096), [S108](observations.md#s108) |
| `Text.wrap.hard` | Allow breaks without word boundaries. | wrap set to hard. | Mapped | [wrap](cases.md#wrap), [S097](observations.md#s097) |
| `Text.wrap.truncate` | Shorten each line at its end with an ellipsis. | truncate in text.rs. | Mapped | [truncate](cases.md#truncate), [S098](observations.md#s098) |
| `Text.wrap.truncate-end` | Explicit end truncation. | truncate-end. | Mapped | [truncate](cases.md#truncate), [S099](observations.md#s099) |
| `Text.wrap.truncate-start` | Ellipsis followed by the tail. | truncate-start. | Mapped | [truncate](cases.md#truncate), [S100](observations.md#s100) |
| `Text.wrap.truncate-middle` | Keep both ends around the ellipsis. | truncate-middle. | Mapped | [truncate](cases.md#truncate), [S101](observations.md#s101) |
| `Text.wrap.zero` | At zero width keep natural wrapped text but truncate to empty. Fresh positive fractions below one occupy one cell. | Wrapping preserves explicit lines at zero width. Truncation keeps only line breaks. An unchanged run can reuse a previous zero-width measurement below half a cell. | Mapped | [width](cases.md#width) |
| `Text.wrap.multiline` | Break each line independently. Reopen styles and links across breaks. | Per-line glyph styles and OSC 8 hyperlinks close before line breaks and reopen on each continuation row. | Mapped | [links](cases.md#links), [S101](observations.md#s101) |
| `Text.wide` | Use display columns. A wide glyph may exceed one available column. | A one-column string can contain a two-cell glyph. Physical frames and explicit clips remain bounded. | Mapped | [wrap](cases.md#wrap), [S102](observations.md#s102) |
| `Text.combining` | Keep marks with their base even at a style boundary. | Split extended graphemes after joining spans. Comparisons normalize to NFC. | Mapped | [wrap](cases.md#wrap), [S103](observations.md#s103) |
| `Text.emoji` | Account for multi-code-point emoji in width and line breaks. | unicode-segmentation and unicode-width determine glyphs and columns. | Mapped | [S104](observations.md#s104) |
| `Text.tab` | Expand tabs to tab stops. | split expands to the next multiple of eight. | Mapped | [S105](observations.md#s105) |
| `Text.lines` | Preserve line breaks and blank lines. Strip carriage returns. | flatten retains LF, split preserves blank lines. | Mapped | [S106](observations.md#s106), [S109](observations.md#s109) |
| `Text.space` | Preserve leading and internal spaces. Trim trailing unpainted cells on output. | `Frame::lines` trims trailing spaces except painted backgrounds in styled output. | Mapped | [S108](observations.md#s108) |

## Color syntax and terminal escapes

Ink 8.0.0 · [colorize.js](https://unpkg.com/ink@8.0.0/build/colorize.js) · [sanitize-ansi.js](https://unpkg.com/ink@8.0.0/build/sanitize-ansi.js) · [ansi-tokenizer.js](https://unpkg.com/ink@8.0.0/build/ansi-tokenizer.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `Color.black` | Named foreground or background. | `ansi::color` accepts black. | Mapped | [palette](cases.md#palette) |
| `Color.red` | Named foreground or background. | `ansi::color` accepts red. | Mapped | [spans](cases.md#spans) |
| `Color.green` | Named foreground or background. | `ansi::color` accepts green. | Mapped | [palette](cases.md#palette) |
| `Color.yellow` | Named foreground or background. | `ansi::color` accepts yellow. | Mapped | [spans](cases.md#spans) |
| `Color.blue` | Named foreground or background. | `ansi::color` accepts blue. | Mapped | [spans](cases.md#spans) |
| `Color.magenta` | Named foreground or background. | `ansi::color` accepts magenta. | Mapped | [palette](cases.md#palette) |
| `Color.cyan` | Named foreground or background. | `ansi::color` accepts cyan. | Mapped | [palette](cases.md#palette) |
| `Color.white` | Named foreground or background. | `ansi::color` accepts white. | Mapped | [palette](cases.md#palette) |
| `Color.blackBright` | Named foreground or background. | `ansi::color` accepts blackBright. | Mapped | [palette](cases.md#palette) |
| `Color.redBright` | Named foreground or background. | `ansi::color` accepts redBright. | Mapped | [palette](cases.md#palette) |
| `Color.greenBright` | Named foreground or background. | `ansi::color` accepts greenBright. | Mapped | [palette](cases.md#palette) |
| `Color.yellowBright` | Named foreground or background. | `ansi::color` accepts yellowBright. | Mapped | [palette](cases.md#palette) |
| `Color.blueBright` | Named foreground or background. | `ansi::color` accepts blueBright. | Mapped | [palette](cases.md#palette) |
| `Color.magentaBright` | Named foreground or background. | `ansi::color` accepts magentaBright. | Mapped | [palette](cases.md#palette) |
| `Color.cyanBright` | Named foreground or background. | `ansi::color` accepts cyanBright. | Mapped | [palette](cases.md#palette) |
| `Color.whiteBright` | Named foreground or background. | `ansi::color` accepts whiteBright. | Mapped | [palette](cases.md#palette) |
| `Color.gray` | Alias of bright black. | `ansi::color` accepts gray. | Mapped | [palette](cases.md#palette) |
| `Color.grey` | Alias of bright black. | `ansi::color` accepts grey. | Mapped | [palette](cases.md#palette) |
| `Color.hex` | Hex colors through Chalk, including short RGB and six-digit RGB. | Short and six-digit hex resolve to RGB before palette conversion. | Mapped | [depth](cases.md#depth) |
| `Color.rgb` | rgb(r,g,b) accepts whitespace around channels. | Three decimal byte channels accept surrounding whitespace. | Mapped | [depth](cases.md#depth) |
| `Color.ansi256` | Indexed ansi256(n), including space around the index. | Accepts one optional space on either side of the index and converts it for basic terminals. | Mapped | [depth](cases.md#depth) |
| `Color.unset` | Falsy or unknown color names leave text uncolored. | Empty and unknown names preserve the inherited style. Invalid backgrounds leave no padded cells. | Mapped | [depth](cases.md#depth) |
| `Color.depth` | Adapt styling and RGB conversion to Chalk’s detected or forced color level. | Component colors use the forced level or detected terminal palette. Embedded SGR retains its explicit codes. | Mapped | [depth](cases.md#depth), [S120](observations.md#s120) |
| `Text.controls` | Remove nonprinting control characters except tab and LF. | Control characters filtered in flatten. | Mapped | [S107](observations.md#s107) |
| `Text.ansi` | SGR sequences in input can carry styling without taking up columns. | Embedded SGR changes cell styles before measurement. String rendering emits individual style reset codes. | Mapped | [S122](observations.md#s122) |
| `Text.ansi.colon` | Normalize colon-form indexed colors, truecolor and underline before measuring. | Indexed and RGB forms accept the default color space. Underline variants become plain underline and reset independently. Unsupported colon groups are discarded. | Mapped | [escapes](cases.md#escapes) |
| `Text.ansi.osc` | Accept OSC including OSC 8 links and preserve links through wrapping. | OSC 8 hyperlinks track URI, parameters and terminator on cells across wrapping, newlines, clipping and truncation; non-link and unterminated OSC sequences are discarded. | Mapped | [links](cases.md#links) |
| `Text.ansi.cursor` | Discard cursor movement and screen clearing sequences as units, including C1 forms. | The text parser discards ESC and C1 cursor and screen operations, including intermediate bytes. | Mapped | [escapes](cases.md#escapes) |

## Spacing and transformation

Ink 8.0.0 · [components/Newline.js](https://unpkg.com/ink@8.0.0/build/components/Newline.js) · [components/Spacer.js](https://unpkg.com/ink@8.0.0/build/components/Spacer.js) · [components/Transform.js](https://unpkg.com/ink@8.0.0/build/components/Transform.js) · [squash-text-nodes.js](https://unpkg.com/ink@8.0.0/build/squash-text-nodes.js) · [output.js](https://unpkg.com/ink@8.0.0/build/output.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `Newline` | Insert line breaks inside Text. | newline in text. | Mapped | [components](cases.md#components) |
| `Newline.count` | One by default. Zero inserts nothing, larger counts repeat LF. | count repeats LF while flattening. | Mapped | [components](cases.md#components), [S111](observations.md#s111), [S112](observations.md#s112), [S113](observations.md#s113) |
| `Spacer` | Grow a flexible empty box along the main axis. | spacer with flex growth. | Mapped | [components](cases.md#components) |
| `Spacer.row` | Separate siblings horizontally. | spacer inside row. | Mapped | [S114](observations.md#s114) |
| `Spacer.column` | Separate siblings vertically. | spacer inside a sized column. | Mapped | [S115](observations.md#s115) |
| `Transform` | Modify rendered child text before output. | transform with a LineTransform function pointer. | Mapped | [components](cases.md#components), [S123](observations.md#s123) |
| `Transform.children` | Render inline children, omitting null or undefined input. | RSX children flatten to a single run. | Mapped | [components](cases.md#components) |
| `Transform.transform` | Call a function with a line and its zero-based index. Return a string. | `transform_line` accepts captured closures, `TextTransform`, or `LineTransform`, invoking callbacks with exact line indices and clip/wrap order. | Mapped | [components](cases.md#components), [transforms](cases.md#transforms), [S123](observations.md#s123) |
| `Transform.nested` | A transform inside Text changes just its own children. | Nested callbacks run on explicit lines before the enclosing text wraps. | Mapped | [S123](observations.md#s123), [S124](observations.md#s124) |
| `Transform.styles` | Allow effects over styled output including links. | Transforms receive styled and linked lines and preserve returned SGR styles and OSC 8 hyperlinks across wrapping and clipping. | Mapped | [transforms](cases.md#transforms) |

## Permanent output

Ink 8.0.0 · [components/Static.js](https://unpkg.com/ink@8.0.0/build/components/Static.js) · [renderer.js](https://unpkg.com/ink@8.0.0/build/renderer.js) · [ink.js](https://unpkg.com/ink@8.0.0/build/ink.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `Static` | Place completed items above the live region and keep them through updates. | permanent renders new direct children into separate frames. | Mapped | [static](cases.md#static), [inline](cases.md#inline) |
| `Static.items` | Render the slice after the previously committed length. | Each permanent group commits a length. Replacements and reorders at constant length leave scrollback untouched. | Mapped | [static](cases.md#static), [static-items](cases.md#static-items) |
| `Static.children` | Render each new item with its absolute index. | `use_static_items` calls the render function with each appended item and its index in the full list. | Mapped | [static](cases.md#static), [static-items](cases.md#static-items) |
| `Static.style` | Style the item container with Styles. Default absolute column. Empty batches are hidden. | `permanent` uses box layout attributes and measures each new batch within its parent. | Mapped | [static-style](cases.md#static-style) |
| `Static.background` | Pass the nearest background into the permanent subtree. | The nearest background colors text. An explicit group background also fills its padding. | Mapped | [static-style](cases.md#static-style) |
| `Static.identity` | Remount to start a new list. Shrinking resets the start index for subsequent items. | Shrinking updates the committed length even when the list becomes empty. Remounting the keyed group starts from zero. | Mapped | [static-items](cases.md#static-items) |
| `Static.replay` | Keep committed output through redraw and restore history where the output mode requires it. | Output tracks permanent lines and replays history on alternate-screen resume. | Mapped | [inline](cases.md#inline), [alternate](cases.md#alternate) |

## Static styling and visibility

Ink 8.0.0 · [components/Static.js](https://unpkg.com/ink@8.0.0/build/components/Static.js) · [renderer.js](https://unpkg.com/ink@8.0.0/build/renderer.js) · [styles.js](https://unpkg.com/ink@8.0.0/build/styles.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `Static.style.textWrap` | The style type includes textWrap in addition to the shared box style fields. Wrapping is applied to measured text. | `text_wrap` is accepted on `permanent`. As in Ink, each measured child uses its own `wrap` setting. | Mapped | [static-style](cases.md#static-style) |
| `Static.style.display` | Hide the container for an empty batch. Honor display when new items exist. | Empty batches produce no rows. `display: "none"` advances the item index without printing. | Mapped | [static-style](cases.md#static-style) |
| `Static.style.flexDirection` | Default to a column and accept style overrides. | `permanent` defaults to a column and supports `flex_direction` overrides, including reversed rows and columns. | Mapped | [static-style](cases.md#static-style) |
| `Static.style.position` | Default to absolute so the live layout does not move. | Absolute positioning is the default. Relative and static groups use their place in the parent layout for each batch. The live frame excludes committed items. | Mapped | [static-style](cases.md#static-style) |
| `Static.visibility` | Suppress static output under a display-none ancestor. | Items added under a hidden ancestor stay unprinted when it becomes visible. Newly appended items print normally. | Mapped | [static-style](cases.md#static-style) |
