# Boxes and layout

[Inventory and key](README.md) · [Bundled cases](cases.md) · [Headless comparisons](observations.md)

`Box` maps to `row` or `column`. Each row below names an Ink property or a specific value. Dimensions use terminal cells. See [accessibility](access.md) for all four ARIA properties, [text](text.md) for shared color formats and [measurements](hooks.md#snapshots-and-reactive-layout) for geometry.

Rust sources include [style.rs](../../src/style.rs), [layout.rs](../../src/layout.rs), [frame.rs](../../src/frame.rs), [tree.rs](../../src/tree.rs).

- [Containers and dimensions](#containers-and-dimensions)
- [Spacing and gaps](#spacing-and-gaps)
- [Flex and alignment](#flex-and-alignment)
- [Position, clipping and scrolling](#position-clipping-and-scrolling)
- [Border presets, custom sides and colors](#border-presets-custom-sides-and-colors)

## Containers and dimensions

Ink 8.0.0 · [components/Box.js](https://unpkg.com/ink@8.0.0/build/components/Box.js) · [styles.js](https://unpkg.com/ink@8.0.0/build/styles.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `Box` | Flex container with children, optional ref and style props. | row and column select terminal containers with flex layout. | Mapped | [components](cases.md#components), [flex](cases.md#flex) |
| `Box.children` | Lay out elements in child order, including fragments and conditional children. | Nested RSX children on the retained tree. | Mapped | [components](cases.md#components), [position](cases.md#position) |
| `Box.ref` | Forward a native element ref for synchronous and reactive measurement. | Attach `use_box_ref()` with `box_ref`. Read `node_id()` and `measure()` for a snapshot or `metrics()` to subscribe. | Mapped | [refs](cases.md#refs) |
| `Box.width` | Width in cells or a percentage of the containing block. Auto when omitted. | width. Numeric, percentage and fractional percentage samples. | Mapped | [S001](observations.md#s001), [S012](observations.md#s012), [S119](observations.md#s119) |
| `Box.height` | Height in rows or a percentage. Auto when omitted. | height. Percentages need a definite parent height. | Mapped | [S002](observations.md#s002), [S013](observations.md#s013) |
| `Box.minWidth` | Lower bound in cells. | `min_width` defaults to zero. | Mapped | [S003](observations.md#s003) |
| `Box.minHeight` | Lower bound in rows or percent. | `min_height` defaults to zero. | Mapped | [S004](observations.md#s004), [S014](observations.md#s014) |
| `Box.maxWidth` | Upper bound in cells. Text may wrap again. | `max_width` defaults to auto. | Mapped | [S005](observations.md#s005) |
| `Box.maxHeight` | Upper bound in rows or percent. Combine with overflow to clip. | `max_height` defaults to auto. | Mapped | [S006](observations.md#s006), [S015](observations.md#s015) |
| `Box.aspectRatio` | Derive an unspecified dimension from width divided by height. | `aspect_ratio` passes a number to Taffy. | Mapped | [S007](observations.md#s007) |
| `Box.display` | Choose flex or none. Hidden children should occupy no space. | display none removes a subtree from layout and static collection. | Mapped | [position](cases.md#position), [S011](observations.md#s011) |
| `Box.display.flex` | Participate in normal layout by default. | Implicit flex in `Node::style`. | Mapped | [flex](cases.md#flex) |
| `Box.display.none` | Hide the box and its descendants. | `Scene::children` skips the box. | Mapped | [S011](observations.md#s011), [position](cases.md#position) |
| `Box.backgroundColor` | Fill the box and pass the color down through nested text and boxes. | `background_color` fills cells and preserves painted spaces in styled strings. | Mapped | [S121](observations.md#s121) |
| `Box.styleRemoval` | Clearing a dynamic property restores its default and recomputes layout. | Rebuilds Taffy styles per frame. Removing size, position and insets from a keyed box matches a fresh mount. | Mapped | [insets](cases.md#insets) |

## Spacing and gaps

Ink 8.0.0 · [styles.js](https://unpkg.com/ink@8.0.0/build/styles.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `Box.padding` | Inner spacing on all four edges. Default 0. | padding in cells. | Mapped | [S017](observations.md#s017) |
| `Box.paddingX` | Inner spacing on left and right. Default 0. | `padding_x` in cells. | Mapped | [S018](observations.md#s018) |
| `Box.paddingY` | Inner spacing on top and bottom. Default 0. | `padding_y` in cells. | Mapped | [S019](observations.md#s019) |
| `Box.paddingTop` | Inner spacing on top. Default 0. | `padding_top` in cells. | Mapped | [S022](observations.md#s022) |
| `Box.paddingRight` | Inner spacing on right. Default 0. | `padding_right` in cells. | Mapped | [S021](observations.md#s021) |
| `Box.paddingBottom` | Inner spacing on bottom. Default 0. | `padding_bottom` in cells. | Mapped | [S023](observations.md#s023) |
| `Box.paddingLeft` | Inner spacing on left. Default 0. | `padding_left` in cells. | Mapped | [S020](observations.md#s020) |
| `Box.margin` | Outer spacing on all four edges. Default 0. | margin in cells. | Mapped | [S024](observations.md#s024) |
| `Box.marginX` | Outer spacing on left and right. Default 0. | `margin_x` in cells. | Mapped | [S025](observations.md#s025) |
| `Box.marginY` | Outer spacing on top and bottom. Default 0. | `margin_y` in cells. | Mapped | [S026](observations.md#s026) |
| `Box.marginTop` | Outer spacing on top. Default 0. | `margin_top` in cells. | Mapped | [S029](observations.md#s029) |
| `Box.marginRight` | Outer spacing on right. Default 0. | `margin_right` in cells. | Mapped | [S028](observations.md#s028) |
| `Box.marginBottom` | Outer spacing on bottom. Default 0. | `margin_bottom` in cells. | Mapped | [S030](observations.md#s030) |
| `Box.marginLeft` | Outer spacing on left. Default 0. | `margin_left` in cells. | Mapped | [S027](observations.md#s027) |
| `Box.gap` | Space between both axes. Default 0. | gap in cells. | Mapped | [S031](observations.md#s031) |
| `Box.columnGap` | Space between columns. Default 0. | `column_gap` in cells. | Mapped | [S032](observations.md#s032) |
| `Box.rowGap` | Space between rows. Default 0. | `row_gap` in cells. | Mapped | [S033](observations.md#s033) |
| `Box.spacingPrecedence` | A side overrides its axis, which overrides the shorthand. Specific gaps override gap. | `Node::edges` and `apply_flex`. Sample combines padding, X and left. | Mapped | [S116](observations.md#s116) |

## Flex and alignment

Ink 8.0.0 · [styles.js](https://unpkg.com/ink@8.0.0/build/styles.js) · [components/Box.js](https://unpkg.com/ink@8.0.0/build/components/Box.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `Box.flexGrow` | Share positive free space by weight. Default 0. | `flex_grow`. Spacer defaults to 1. | Mapped | [S008](observations.md#s008), [flex](cases.md#flex) |
| `Box.flexShrink` | Distribute a deficit by shrink weight. Default 1, zero resists shrinking. | `flex_shrink` controls sizing. Strings include overflow writes beyond the layout width. | Mapped | [S009](observations.md#s009) |
| `Box.flexBasis` | Initial main-axis size in cells or percent. Otherwise intrinsic. | `flex_basis` supports lengths, percentages and auto. | Mapped | [S010](observations.md#s010), [S016](observations.md#s016) |
| `Box.flexDirection` | Main axis and item order. Default row. | `flex_direction` maps to Taffy. | Mapped | [S034](observations.md#s034) |
| `Box.flexDirection.row` | Left to right. | `flex_direction` = row | Mapped | [S034](observations.md#s034) |
| `Box.flexDirection.column` | Top to bottom. | `flex_direction` = column | Mapped | [S035](observations.md#s035) |
| `Box.flexDirection.row-reverse` | Right to left. | `flex_direction` = row-reverse | Mapped | [S036](observations.md#s036), [position](cases.md#position) |
| `Box.flexDirection.column-reverse` | Bottom to top. | `flex_direction` = column-reverse | Mapped | [S037](observations.md#s037) |
| `Box.flexWrap` | Wrap and line stacking. Default nowrap. | `flex_wrap` maps to Taffy. | Mapped | [S038](observations.md#s038) |
| `Box.flexWrap.nowrap` | Keep one line. | `flex_wrap` = nowrap | Mapped | [S038](observations.md#s038) |
| `Box.flexWrap.wrap` | Allow multiple lines. | `flex_wrap` = wrap | Mapped | [S039](observations.md#s039), [position](cases.md#position) |
| `Box.flexWrap.wrap-reverse` | Stack lines in reverse. | `flex_wrap` = wrap-reverse | Mapped | [S040](observations.md#s040) |
| `Box.alignItems` | Default cross-axis alignment. Default stretch. | `align_items` maps to Taffy. | Mapped | [S041](observations.md#s041) |
| `Box.alignItems.flex-start` | Pack at the start. | `align_items` = flex-start | Mapped | [S041](observations.md#s041) |
| `Box.alignItems.center` | Center on the axis. | `align_items` = center | Mapped | [S042](observations.md#s042) |
| `Box.alignItems.flex-end` | Pack at the end. | `align_items` = flex-end | Mapped | [S043](observations.md#s043) |
| `Box.alignItems.stretch` | Expand across free space. | `align_items` = stretch | Mapped | [S044](observations.md#s044) |
| `Box.alignItems.baseline` | Align text baselines. | `align_items` = baseline | Mapped | [S045](observations.md#s045) |
| `Box.alignSelf` | Per-child cross-axis override. Default auto. | `align_self` overrides the row alignment for one child. | Mapped | [S051](observations.md#s051) |
| `Box.alignSelf.flex-start` | Pack at the start. | `align_self` = flex-start | Mapped | [S046](observations.md#s046) |
| `Box.alignSelf.center` | Center on the axis. | `align_self` = center | Mapped | [S047](observations.md#s047) |
| `Box.alignSelf.flex-end` | Pack at the end. | `align_self` = flex-end | Mapped | [S048](observations.md#s048) |
| `Box.alignSelf.auto` | Use the parent setting. | `align_self` = auto | Mapped | [S049](observations.md#s049) |
| `Box.alignSelf.stretch` | Expand across free space. | `align_self` = stretch | Mapped | [S050](observations.md#s050) |
| `Box.alignSelf.baseline` | Align text baselines. | A single baseline row aligns siblings within the line height. | Mapped | [S051](observations.md#s051) |
| `Box.alignContent` | Wrapped line distribution. Default flex-start. | `align_content` maps to Taffy. | Mapped | [S058](observations.md#s058) |
| `Box.alignContent.flex-start` | Pack at the start. | `align_content` = flex-start | Mapped | [S058](observations.md#s058) |
| `Box.alignContent.flex-end` | Pack at the end. | `align_content` = flex-end | Mapped | [S059](observations.md#s059) |
| `Box.alignContent.center` | Center on the axis. | `align_content` = center | Mapped | [S060](observations.md#s060) |
| `Box.alignContent.stretch` | Expand across free space. | `align_content` = stretch | Mapped | [S061](observations.md#s061) |
| `Box.alignContent.space-between` | Distribute the interior gaps. | `align_content` = space-between | Mapped | [S062](observations.md#s062) |
| `Box.alignContent.space-around` | Outer gaps half as wide as inner gaps. | `align_content` = space-around | Mapped | [S063](observations.md#s063) |
| `Box.alignContent.space-evenly` | Equal outer and inner gaps. | `align_content` = space-evenly | Mapped | [S064](observations.md#s064) |
| `Box.justifyContent` | Main-axis distribution. Default flex-start. | `justify_content` maps to Taffy. | Mapped | [S052](observations.md#s052) |
| `Box.justifyContent.flex-start` | Pack at the start. | `justify_content` = flex-start | Mapped | [S052](observations.md#s052) |
| `Box.justifyContent.center` | Center on the axis. | `justify_content` = center | Mapped | [S053](observations.md#s053) |
| `Box.justifyContent.flex-end` | Pack at the end. | `justify_content` = flex-end | Mapped | [S054](observations.md#s054) |
| `Box.justifyContent.space-between` | Distribute the interior gaps. | `justify_content` = space-between | Mapped | [S055](observations.md#s055) |
| `Box.justifyContent.space-around` | Outer gaps half as wide as inner gaps. | `justify_content` = space-around | Mapped | [S056](observations.md#s056) |
| `Box.justifyContent.space-evenly` | Equal outer and inner gaps. | `justify_content` = space-evenly | Mapped | [S057](observations.md#s057) |

## Position, clipping and scrolling

Ink 8.0.0 · [styles.js](https://unpkg.com/ink@8.0.0/build/styles.js) · [render-node-to-output.js](https://unpkg.com/ink@8.0.0/build/render-node-to-output.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `Box.position` | Choose relative, absolute or static. Default relative. | Boxes are relative by default. Explicit static and absolute positions use Taffy positioning. | Mapped | [S065](observations.md#s065) |
| `Box.position.relative` | Stay in flow and offset the painted child. | Insets offset the box and its measurements without moving siblings. | Mapped | [S065](observations.md#s065) |
| `Box.position.absolute` | Leave normal flow and position against the containing block. | position = absolute. Test numeric offsets inside borders separately. | Mapped | [S066](observations.md#s066), [position](cases.md#position) |
| `Box.position.static` | Ignore insets and avoid establishing a positioned containing block. | Static boxes ignore their own insets. Absolute descendants use the nearest positioned ancestor for painting and measurement. | Mapped | [S067](observations.md#s067), [insets](cases.md#insets) |
| `Box.top` | Offset from the top edge in cells or percent. Unset by default. | `top` accepts cell counts or percentages relative to the containing box inside its border. | Mapped | [S072](observations.md#s072), [S073](observations.md#s073) |
| `Box.right` | Offset from the right edge in cells or percent. Unset by default. | `right` accepts cell counts or percentages relative to the containing box inside its border. | Mapped | [S070](observations.md#s070), [S071](observations.md#s071) |
| `Box.bottom` | Offset from the bottom edge in cells or percent. Unset by default. | `bottom` accepts cell counts or percentages relative to the containing box inside its border. | Mapped | [S074](observations.md#s074), [S075](observations.md#s075) |
| `Box.left` | Offset from the left edge in cells or percent. Unset by default. | `left` accepts cell counts or percentages relative to the containing box inside its border. | Mapped | [S068](observations.md#s068), [S069](observations.md#s069) |
| `Box.overflow` | Overflow on both axes. Default visible. Axis settings win. | overflow controls clipping inside the border. | Mapped | [S077](observations.md#s077) |
| `Box.overflow.hidden` | Clip child output to the content viewport. | overflow = hidden | Mapped | [S077](observations.md#s077) |
| `Box.overflow.visible` | Let children extend beyond this box. | overflow = visible | Mapped | [S076](observations.md#s076) |
| `Box.overflowX` | Overflow on X. Default visible. Axis settings win. | `overflow_x` controls clipping inside the border. | Mapped | [S079](observations.md#s079) |
| `Box.overflowX.hidden` | Clip child output to the content viewport. | `overflow_x` = hidden | Mapped | [S079](observations.md#s079) |
| `Box.overflowX.visible` | Let children extend beyond this box. | `overflow_x` = visible | Mapped | [S078](observations.md#s078) |
| `Box.overflowY` | Overflow on Y. Default visible. Axis settings win. | `overflow_y` controls clipping inside the border. | Mapped | [S081](observations.md#s081) |
| `Box.overflowY.hidden` | Clip child output to the content viewport. | `overflow_y` = hidden | Mapped | [S081](observations.md#s081) |
| `Box.overflowY.visible` | Let children extend beyond this box. | `overflow_y` = visible | Mapped | [S080](observations.md#s080) |
| `Box.contentOffsetX` | Shift children left by a cell count. Default 0. | `content_offset_x`. Measurements stay in layout coordinates. | Mapped | [S082](observations.md#s082), [scroll](cases.md#scroll) |
| `Box.contentOffsetY` | Shift children up by a cell count. Default 0. | `content_offset_y`. Measurements stay in layout coordinates. | Mapped | [S083](observations.md#s083), [scroll](cases.md#scroll) |
| `Box.overflow.wide` | Clip a partial wide glyph without overwriting adjacent text. | `Frame::put` skips a cell pair that straddles the clip. | Mapped | [scroll](cases.md#scroll) |
| `Box.scrollBounds` | The application chooses and clamps the offset using client and content sizes. | `use_box_metrics` and explicit offsets. No implicit scroll controller. | Mapped | [scroll-bounds](cases.md#scroll-bounds) |

## Border presets, custom sides and colors

Ink 8.0.0 · [styles.js](https://unpkg.com/ink@8.0.0/build/styles.js) · [render-border.js](https://unpkg.com/ink@8.0.0/build/render-border.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `Box.borderStyle` | Optional named style or custom eight-part border. | `border_style` accepts a preset, an eight-character string or a `BorderStyle` with eight independent strings. | Mapped | [borders](cases.md#borders), [custom](cases.md#custom) |
| `Box.borderStyle.single` | Draw the single preset. | `border_style` = single | Mapped | [borders](cases.md#borders), [S088](observations.md#s088) |
| `Box.borderStyle.double` | Draw the double preset. | `border_style` = double | Mapped | [borders](cases.md#borders), [S090](observations.md#s090) |
| `Box.borderStyle.round` | Draw the round preset. | `border_style` = round | Mapped | [borders](cases.md#borders), [S089](observations.md#s089) |
| `Box.borderStyle.bold` | Draw the bold preset. | `border_style` = bold | Mapped | [borders](cases.md#borders), [S091](observations.md#s091) |
| `Box.borderStyle.classic` | Draw the classic preset. | `border_style` = classic | Mapped | [borders](cases.md#borders), [S094](observations.md#s094) |
| `Box.borderStyle.singleDouble` | Draw the singleDouble preset. | `border_style` = singleDouble | Mapped | [borders](cases.md#borders), [S092](observations.md#s092) |
| `Box.borderStyle.doubleSingle` | Draw the doubleSingle preset. | `border_style` = doubleSingle | Mapped | [borders](cases.md#borders), [S093](observations.md#s093) |
| `Box.borderStyle.arrow` | Draw the arrow preset. | `border_style` = arrow | Mapped | [borders](cases.md#borders), [S095](observations.md#s095) |
| `Box.borderStyle.custom.topLeft` | Supply the topLeft border string. | `BorderStyle.top_left` | Mapped | [custom](cases.md#custom) |
| `Box.borderStyle.custom.top` | Supply the top border string. | `BorderStyle.top` | Mapped | [custom](cases.md#custom) |
| `Box.borderStyle.custom.topRight` | Supply the topRight border string. | `BorderStyle.top_right` | Mapped | [custom](cases.md#custom) |
| `Box.borderStyle.custom.right` | Supply the right border string. | `BorderStyle.right` | Mapped | [custom](cases.md#custom) |
| `Box.borderStyle.custom.bottomRight` | Supply the bottomRight border string. | `BorderStyle.bottom_right` | Mapped | [custom](cases.md#custom) |
| `Box.borderStyle.custom.bottom` | Supply the bottom border string. | `BorderStyle.bottom` | Mapped | [custom](cases.md#custom) |
| `Box.borderStyle.custom.bottomLeft` | Supply the bottomLeft border string. | `BorderStyle.bottom_left` | Mapped | [custom](cases.md#custom) |
| `Box.borderStyle.custom.left` | Supply the left border string. | `BorderStyle.left` | Mapped | [custom](cases.md#custom) |
| `Box.borderTop` | Top visibility. On when bordered. | `border_top` | Mapped | [S084](observations.md#s084) |
| `Box.borderRight` | Right visibility. On when bordered. | `border_right` | Mapped | [S087](observations.md#s087) |
| `Box.borderBottom` | Bottom visibility. On when bordered. | `border_bottom` | Mapped | [S085](observations.md#s085) |
| `Box.borderLeft` | Left visibility. On when bordered. | `border_left` | Mapped | [S086](observations.md#s086) |
| `Box.borderColor` | All sides foreground. No explicit color by default. | `border_color` | Mapped | [borders](cases.md#borders) |
| `Box.borderTopColor` | Top foreground. Overrides borderColor. | `border_top_color` | Mapped | [border-colors](cases.md#border-colors) |
| `Box.borderRightColor` | Right foreground. Overrides borderColor. | `border_right_color` | Mapped | [border-colors](cases.md#border-colors) |
| `Box.borderBottomColor` | Bottom foreground. Overrides borderColor. | `border_bottom_color` | Mapped | [border-colors](cases.md#border-colors) |
| `Box.borderLeftColor` | Left foreground. Overrides borderColor. | `border_left_color` | Mapped | [border-colors](cases.md#border-colors) |
| `Box.borderBackgroundColor` | All sides background. No explicit color by default. | `border_background_color` | Mapped | [border-colors](cases.md#border-colors) |
| `Box.borderTopBackgroundColor` | Top background. Overrides borderBackgroundColor. | `border_top_background_color` | Mapped | [border-colors](cases.md#border-colors) |
| `Box.borderRightBackgroundColor` | Right background. Overrides borderBackgroundColor. | `border_right_background_color` | Mapped | [border-colors](cases.md#border-colors) |
| `Box.borderBottomBackgroundColor` | Bottom background. Overrides borderBackgroundColor. | `border_bottom_background_color` | Mapped | [border-colors](cases.md#border-colors) |
| `Box.borderLeftBackgroundColor` | Left background. Overrides borderBackgroundColor. | `border_left_background_color` | Mapped | [border-colors](cases.md#border-colors) |
| `Box.borderDimColor` | All sides dimming. Off by default. | `border_dim_color` | Mapped | [border-colors](cases.md#border-colors) |
| `Box.borderTopDimColor` | Top dimming. Overrides borderDimColor. | `border_top_dim_color` | Mapped | [border-colors](cases.md#border-colors) |
| `Box.borderRightDimColor` | Right dimming. Overrides borderDimColor. | `border_right_dim_color` | Mapped | [border-colors](cases.md#border-colors) |
| `Box.borderBottomDimColor` | Bottom dimming. Overrides borderDimColor. | `border_bottom_dim_color` | Mapped | [border-colors](cases.md#border-colors) |
| `Box.borderLeftDimColor` | Left dimming. Overrides borderDimColor. | `border_left_dim_color` | Mapped | [border-colors](cases.md#border-colors) |
