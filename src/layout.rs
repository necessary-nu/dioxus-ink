use crate::{
    Cell, Frame, Metrics, TextStyle,
    ansi::Depth,
    frame::Clip,
    text::{ExplicitClip, Text},
    tree::{Kind, Node, NodeId, TerminalTree},
};
use taffy::{NodeId as FlexId, prelude::*};

mod content;
pub use content::{render_to_string, try_render_to_string};

#[derive(Clone, Copy)]
pub(crate) enum Target {
    Viewport(usize, Depth),
    Reader(usize),
    String(Depth),
}

struct BoxNode {
    id: NodeId,
    flex: FlexId,
    style: TextStyle,
    children: Vec<BoxNode>,
}

impl BoxNode {
    fn find(nodes: &[Self], id: NodeId) -> Option<&Self> {
        nodes.iter().find_map(|node| {
            if node.id == id {
                Some(node)
            } else {
                Self::find(&node.children, id)
            }
        })
    }
}

struct Scene<'a> {
    tree: &'a TerminalTree,
    flex: TaffyTree<Text>,
    depth: Depth,
    reader: bool,
    selection: Option<(NodeId, &'a [NodeId])>,
}

#[derive(Clone, Copy)]
struct Origin {
    x: i32,
    y: i32,
    containing_block: (i32, i32),
    scroll_x: i32,
    scroll_y: i32,
    clip: Clip,
    frame_clip: Clip,
    explicit_clip: ExplicitClip,
}

impl TerminalTree {
    /// Inline output has natural height. The row limit clips the viewport after layout.
    /// Panics on invalid text nesting. Use [`Self::try_layout`] to handle this error.
    // [spec:dtui:req:layout.cells]
    pub fn layout(&self, columns: usize, rows: usize) -> Frame {
        self.try_layout(columns, rows)
            .unwrap_or_else(|error| panic!("{error}"))
    }

    // [spec:dtui:req:ink.text.static-style]
    pub(crate) fn layout_roots(
        &self,
        columns: usize,
        target: Target,
        selection: Option<(NodeId, &[NodeId])>,
    ) -> Frame {
        let mut scene = Scene {
            tree: self,
            flex: TaffyTree::new(),
            reader: matches!(target, Target::Reader(_)),
            depth: match target {
                Target::Reader(_) => Depth::Plain,
                Target::String(depth) | Target::Viewport(_, depth) => depth,
            },
            selection,
        };
        let nodes = scene.children(self.roots(), &TextStyle::default());
        let root = scene
            .flex
            .new_with_children(
                Style {
                    flex_direction: FlexDirection::Column,
                    size: Size {
                        width: length(columns as f32),
                        height: auto(),
                    },
                    ..Default::default()
                },
                &flex_ids(&nodes),
            )
            .unwrap();
        scene.compute(root);
        // The group takes its size and offsets from the containing layout,
        // but is painted alone in coordinates relative to its immediate parent.
        let (paint, natural) = if let Some((group, _)) = selection {
            let Some(item) = BoxNode::find(&nodes, group) else {
                return Frame::default();
            };
            let layout = scene.flex.layout(item.flex).unwrap();
            let height = layout.location.y + layout.size.height + layout.margin.bottom;
            (std::slice::from_ref(item), height as usize)
        } else {
            (
                nodes.as_slice(),
                scene.flex.layout(root).unwrap().size.height as usize,
            )
        };
        let (height, right) = match target {
            Target::Reader(rows) | Target::Viewport(rows, _) => (rows.min(natural), columns as i32),
            Target::String(_) => (natural, i32::MAX),
        };
        let mut frame = Frame {
            rows: vec![vec![Cell::default(); columns]; height],
            ..Default::default()
        };
        let clip = Clip {
            left: 0,
            top: 0,
            right,
            bottom: height as i32,
        };
        scene.prepare_nested(paint);
        for node in paint {
            scene.paint(
                node,
                Origin {
                    x: 0,
                    y: 0,
                    containing_block: (0, 0),
                    scroll_x: 0,
                    scroll_y: 0,
                    clip,
                    frame_clip: clip,
                    explicit_clip: ExplicitClip::default(),
                },
                &mut frame,
            );
        }
        frame.finish()
    }
}

fn flex_ids(nodes: &[BoxNode]) -> Vec<FlexId> {
    nodes.iter().map(|n| n.flex).collect()
}

impl Scene<'_> {
    fn children(&mut self, ids: &[NodeId], parent: &TextStyle) -> Vec<BoxNode> {
        let mut nodes = Vec::new();
        for &id in ids {
            let node = &self.tree[id];
            let label = self.reader.then(|| node.reader_label()).flatten();
            if (self.reader && node.flag("aria_hidden", false))
                || node.string("display") == Some("none")
                || matches!(node.kind, Kind::Text(_))
                || (matches!(node.tag(), Some("text" | "transform"))
                    && node.children.is_empty()
                    && label.is_none())
            {
                continue;
            }
            let ids = if node.tag() == Some("permanent") {
                let Some((group, subset)) = self.selection else {
                    continue;
                };
                if group != id {
                    continue;
                }
                subset
            } else {
                &node.children
            };
            let mut style = TextStyle::default();
            let mut children = vec![];
            let flex = if label.is_some()
                || matches!(node.tag(), Some("text" | "transform" | "newline"))
            {
                // A stretched text leaf colors only its glyphs. The box beneath owns the remaining cells.
                let text = if self.reader {
                    Text::reader(
                        label
                            .map(str::to_owned)
                            .unwrap_or_else(|| self.tree.describe(id, None)),
                        node.string("wrap"),
                    )
                } else {
                    Text::new(self.tree, id, parent, self.depth)
                };
                self.flex.new_leaf_with_context(node.style(), text)
            } else {
                style = parent.inherit(node, self.depth);
                children = self.children(ids, &style);
                // Background context colors text. An inherited color alone
                // does not paint padding in a separately rendered group.
                if self.selection.is_some()
                    && node.string("background_color").is_none_or(str::is_empty)
                {
                    style.background = None;
                }
                self.flex
                    .new_with_children(node.style(), &flex_ids(&children))
            }
            .unwrap();
            nodes.push(BoxNode {
                id,
                flex,
                style,
                children,
            });
        }
        nodes
    }

    fn compute(&mut self, root: FlexId) {
        self.flex
            .compute_layout_with_measure(root, Size::MAX_CONTENT, |inputs, _, text, style| {
                taffy::compute_leaf_layout(
                    inputs,
                    style,
                    |_, _| 0.,
                    |known, available| {
                        let Some(text) = &text else {
                            return Size::ZERO;
                        };
                        let limit = known
                            .width
                            .or(available.width.into_option())
                            .unwrap_or(f32::INFINITY);
                        let (w, h) = text.measure(text.cell_limit(limit));
                        Size {
                            width: known.width.unwrap_or(w as f32),
                            height: known.height.unwrap_or(h as f32),
                        }
                    },
                )
            })
            .unwrap();
    }

    // Ink runs nested transforms in both measureTextNode and renderNodeToOutput
    // before Output::get replays outer transforms.
    fn prepare_nested(&mut self, nodes: &[BoxNode]) {
        for item in nodes {
            if let Some(text) = self.flex.get_node_context_mut(item.flex) {
                text.refresh_nested(self.tree);
            }
            self.prepare_nested(&item.children);
        }
    }

    // [spec:dtui:req:ink.text.width]
    fn paint_layout(&self, item: &BoxNode) -> Layout {
        let mut layout = *self.flex.layout(item.flex).unwrap();
        if let Some(text) = self.flex.get_node_context(item.flex) {
            let raw = self.flex.unrounded_layout(item.flex);
            // Yoga rounds text origins down to keep fractional alignment from cutting a glyph.
            layout.location = raw.location;
            let width = raw.content_box_width();
            let cells = text.cell_limit(width);
            if width < 0.5 {
                self.tree
                    .subcell
                    .borrow_mut()
                    .entry(item.id)
                    .or_default()
                    .record(width, cells);
            }
            if cells > 0 && layout.content_box_width() == 0. {
                layout.size.width += 1.;
            }
        }
        layout
    }

    fn paint(&self, item: &BoxNode, mut origin: Origin, frame: &mut Frame) {
        let node = &self.tree[item.id];
        let layout = &self.paint_layout(item);
        origin.place(
            self.flex.style(item.flex).unwrap().position,
            layout.location,
        );
        let width = layout.size.width as usize;
        let height = layout.size.height as usize;
        let border = layout.border;
        frame.metrics.insert(
            item.id,
            Metrics {
                x: origin.x,
                y: origin.y,
                width,
                height,
                client_width: width.saturating_sub((border.left + border.right) as usize),
                client_height: height.saturating_sub((border.top + border.bottom) as usize),
            },
        );
        let x = origin.x.saturating_sub(origin.scroll_x);
        let y = origin.y.saturating_sub(origin.scroll_y);
        let rect = Clip {
            left: x,
            top: y,
            right: x + width as i32,
            bottom: y + height as i32,
        };
        paint_box(
            node,
            frame,
            rect,
            origin.clip,
            &item.style,
            self.depth,
            border,
        );
        if let Some(text) = self.flex.get_node_context(item.flex) {
            text.paint_into(
                layout.content_box_width() as usize,
                x + (border.left + layout.padding.left) as i32,
                y + (border.top + layout.padding.top) as i32,
                origin.clip,
                origin.frame_clip,
                origin.explicit_clip,
                frame,
            );
        }
        origin.scroll(node, rect, border);
        let excess = self.baseline_excess(item, layout);
        for child in &item.children {
            let mut child_origin = origin;
            if excess > 0. {
                let style = self.flex.style(child.flex).unwrap();
                let alignment = style
                    .align_self
                    .unwrap_or(self.flex.style(item.flex).unwrap().align_items);
                let shift = match alignment {
                    AlignItems::FLEX_END => excess,
                    AlignItems::CENTER => excess / 2.,
                    _ => 0.,
                };
                if style.position != Position::Absolute && shift > 0. {
                    let y = self.flex.unrounded_layout(child.flex).location.y;
                    child_origin.y -= (y.floor() - (y - shift).floor()) as i32;
                }
            }
            self.paint(child, child_origin, frame);
        }
    }

    // Yoga aligns a baseline row within the tallest item, even for a single
    // line in a taller container. Taffy distributes the entire cross size.
    fn baseline_excess(&self, item: &BoxNode, layout: &Layout) -> f32 {
        let style = self.flex.style(item.flex).unwrap();
        if !matches!(
            style.flex_direction,
            FlexDirection::Row | FlexDirection::RowReverse
        ) || style.flex_wrap != FlexWrap::NoWrap
            || !item.children.iter().any(|child| {
                let child = self.flex.style(child.flex).unwrap();
                child.position != Position::Absolute
                    && child.align_self.unwrap_or(style.align_items) == AlignItems::BASELINE
            })
        {
            return 0.;
        }
        let height = item
            .children
            .iter()
            .filter(|child| self.flex.style(child.flex).unwrap().position != Position::Absolute)
            .map(|child| self.flex.unrounded_layout(child.flex))
            .map(|child| child.size.height + child.margin.top + child.margin.bottom)
            .fold(0., f32::max);
        (layout.content_box_height() - height).max(0.)
    }
}

impl Origin {
    // An absolute layout location is already relative to the containing block.
    // Static ancestors still contribute clipping and scroll offsets.
    // [spec:dtui:req:ink.layout.position]
    fn place(&mut self, position: Position, location: taffy::geometry::Point<f32>) {
        if position == Position::Absolute {
            (self.x, self.y) = self.containing_block;
        }
        self.x += location.x.floor() as i32;
        self.y += location.y.floor() as i32;
        if position != Position::Static {
            self.containing_block = (self.x, self.y);
        }
    }

    // [spec:dtui:req:ink.layout.scroll]
    fn scroll(&mut self, node: &Node, rect: Clip, border: Rect<f32>) {
        let hidden = |axis| node.string(axis).or(node.string("overflow")) == Some("hidden");
        if hidden("overflow_x") {
            let left = rect.left + border.left as i32;
            let right = rect.right - border.right as i32;
            self.clip.left = self.clip.left.max(left);
            self.clip.right = self.clip.right.min(right);
            self.explicit_clip.intersect_x(left, right);
        }
        if hidden("overflow_y") {
            let top = rect.top + border.top as i32;
            let bottom = rect.bottom - border.bottom as i32;
            self.clip.top = self.clip.top.max(top);
            self.clip.bottom = self.clip.bottom.min(bottom);
            self.explicit_clip.intersect_y(top, bottom);
        }
        self.scroll_x = self
            .scroll_x
            .saturating_add(node.number("content_offset_x").unwrap_or_default() as i32);
        self.scroll_y = self
            .scroll_y
            .saturating_add(node.number("content_offset_y").unwrap_or_default() as i32);
    }
}

fn paint_box(
    node: &Node,
    frame: &mut Frame,
    rect: Clip,
    clip: Clip,
    style: &TextStyle,
    depth: Depth,
    border: Rect<f32>,
) {
    if style.background.is_some() {
        for y in rect.top.max(clip.top)..rect.bottom.min(clip.bottom) {
            for x in rect.left.max(clip.left)..rect.right.min(clip.right) {
                frame.put(clip, x, y, " ", style);
            }
        }
    }
    if let Some(image) = crate::PixelImage::from_node(node) {
        let vis_left = rect.left.max(clip.left).max(0);
        let vis_right = rect.right.min(clip.right);
        let vis_top = rect.top.max(clip.top).max(0);
        let vis_bottom = rect.bottom.min(clip.bottom);
        let total_rows = (rect.bottom - rect.top).max(1) as u32;
        if vis_left < vis_right && vis_top < vis_bottom && image.height > 0 && image.width > 0 {
            let skipped_rows = (vis_top - rect.top).max(0) as u32;
            let vis_rows = (vis_bottom - vis_top) as u32;
            let src_y_px =
                (u64::from(skipped_rows) * u64::from(image.height) / u64::from(total_rows)) as u32;
            let src_end_px = (u64::from(skipped_rows + vis_rows) * u64::from(image.height))
                .div_ceil(u64::from(total_rows)) as u32;
            let src_h_px = src_end_px.min(image.height).saturating_sub(src_y_px).max(1);
            frame.graphics.push(crate::GraphicPlacement {
                x: vis_left as usize,
                y: vis_top as usize,
                cols: (vis_right - vis_left) as usize,
                rows: vis_rows as usize,
                src_y_px,
                src_h_px,
                image,
            });
        }
    }
    let Some([tl, top, tr, right, br, bottom, bl, left]) = node.border_parts() else {
        return;
    };
    let border_style = |side| TextStyle::border(node, side, depth);
    let x1 = rect.left;
    let x2 = rect.right - 1;
    let y1 = rect.top;
    let y2 = rect.bottom - 1;
    let first = y1 + border.top as i32;
    let last = rect.bottom - border.bottom as i32;
    for (side, x, edge, piece) in [
        ("left", x1, border.left, left),
        ("right", x2, border.right, right),
    ] {
        if edge > 0. {
            let style = border_style(side);
            for y in first.max(clip.top)..last.min(clip.bottom) {
                frame.border_piece(clip, x, y, piece, &style);
            }
        }
    }

    let repeats = (rect.right - rect.left - border.left as i32 - border.right as i32).max(0);
    for (side, y, edge, start, pattern, end) in [
        ("top", y1, border.top, tl, top, tr),
        ("bottom", y2, border.bottom, bl, bottom, br),
    ] {
        if edge == 0. || y < clip.top || y >= clip.bottom {
            continue;
        }
        let style = border_style(side);
        let mut x = x1;
        if border.left > 0. {
            x = frame.border_piece(clip, x, y, start, &style);
        }
        for _ in 0..repeats {
            if x >= clip.right {
                break;
            }
            let next = frame.border_piece(clip, x, y, pattern, &style);
            if next == x {
                break;
            }
            x = next;
        }
        if border.right > 0. {
            frame.border_piece(clip, x, y, end, &style);
        }
    }
}

impl Frame {
    // [spec:dtui:req:ink.layout.custom]
    fn border_piece(
        &mut self,
        clip: Clip,
        mut x: i32,
        y: i32,
        piece: &str,
        style: &TextStyle,
    ) -> i32 {
        use unicode_segmentation::UnicodeSegmentation;
        use unicode_width::UnicodeWidthStr;

        for glyph in piece.graphemes(true) {
            if glyph.contains(char::is_control) {
                continue;
            }
            self.put(clip, x, y, glyph, style);
            x = x.saturating_add(glyph.width() as i32);
        }
        x
    }
}

#[cfg(test)]
mod tests {
    use super::content::render_string;
    use super::*;
    use crate::prelude::*;
    use dioxus_vdom::AttributeValue;

    fn mount(app: fn() -> Element) -> TerminalTree {
        let mut tree = TerminalTree::default();
        VirtualDom::new(app).rebuild(&mut tree);
        tree
    }

    fn panel() -> Element {
        rsx! {
            row { border_style: "round", padding_x: 1, background_color: "black",
                text { color: "red", "A" text { bold: true, "\u{301}" } }
                spacer {}
                text { "界" }
            }
        }
    }

    fn scrolled() -> Element {
        rsx! {
            row { width: 6, overflow: "hidden", content_offset_x: 2,
                row { width: 8, flex_shrink: 0, text { "A界bcdef" } }
            }
        }
    }

    // [spec:dtui:req:layout.cells/test]
    #[test]
    fn styled_graphemes_and_clipping_match_ink() -> Result<(), String> {
        struct Geometry {
            output: String,
            first: Cell,
            wide: Cell,
            continuation: Cell,
            bounds: Metrics,
            clipped: String,
            child: Metrics,
        }

        fn render_boxes() -> Geometry {
            let tree = mount(panel);
            let frame = tree.layout(12, 4);
            let scroll = mount(scrolled);
            let clipped = scroll.layout(7, 2);
            Geometry {
                output: frame.plain(),
                first: frame.rows[1][2].clone(),
                wide: frame.rows[1][8].clone(),
                continuation: frame.rows[1][9].clone(),
                bounds: frame.measure(tree.roots()[0]).unwrap(),
                clipped: clipped.plain(),
                child: clipped
                    .measure(scroll[scroll.roots()[0]].children[0])
                    .unwrap(),
            }
        }
        fn assert_geometry(
            Geometry {
                output,
                first,
                wide,
                continuation,
                bounds,
                clipped,
                child,
            }: Geometry,
        ) -> Result<(), String> {
            if output != "╭──────────╮\n│ A\u{301}     界 │\n╰──────────╯"
                || first.symbol != "A\u{301}"
                || first.style.color.as_deref() != Some("red")
                || wide.symbol != "界"
                || !continuation.symbol.is_empty()
                || wide.style.background.as_deref() != Some("black")
            {
                return Err(format!(
                    "invalid cells {output:?} {first:?} {wide:?} {continuation:?}"
                ));
            }
            if bounds
                != (Metrics {
                    x: 0,
                    y: 0,
                    width: 12,
                    height: 3,
                    client_width: 10,
                    client_height: 1,
                })
                || child.x != 0
                || child.width != 8
                || clipped != " bcdef"
            {
                return Err(format!("geometry {bounds:?} {child:?} {clipped:?}"));
            }
            Ok(())
        }
        let geometry = render_boxes();
        assert_geometry(geometry)
    }

    #[test]
    fn wraps_and_truncates_each_explicit_line() {
        fn lines() -> Element {
            rsx! {
                column {
                    text { "abc defghi" }
                    text { wrap: "hard", "abc defghi" }
                    text { wrap: "truncate-middle", "abcdefgh" newline {} "1234567" }
                    text { wrap: "truncate-start", "abcdefgh" }
                    text { wrap: "truncate", "abcdefgh" }
                }
            }
        }
        assert_eq!(
            render_to_string(lines, 6),
            "abc\ndefghi\nabc de\nfghi\nabc…gh\n123…67\n…defgh\nabcde…"
        );
    }

    #[test]
    fn clips_trailing_wide_character_before_adjacent_text() {
        fn app() -> Element {
            rsx! {
                row {
                    row { width: 3, overflow_x: "hidden",
                        row { width: 4, flex_shrink: 0, text { "ab界" } }
                    }
                    text { "X" }
                }
            }
        }
        assert_eq!(render_to_string(app, 6), "ab X");
    }

    mod permanent;
    mod position;
    mod scroll;

    #[test]
    fn baseline_row_aligns_siblings_within_line() {
        fn app() -> Element {
            rsx! {
                row { height: 5, align_items: "flex-end",
                    row { align_self: "baseline", text { "A" } }
                    text { "B\nb" }
                    text { "C" }
                }
            }
        }
        assert_eq!(render_to_string(app, 6), "AB\n bC\n\n\n");
    }

    #[test]
    fn string_overflow_respects_explicit_clips() {
        fn wide() -> Element {
            rsx! { text { "a界b" } }
        }
        fn clipped() -> Element {
            rsx! { row { overflow: "hidden", text { "a界b" } } }
        }
        fn oversized() -> Element {
            rsx! {
                row {
                    row { width: 8, flex_shrink: 0, text { "A" } }
                    text { "B" }
                }
            }
        }
        assert_eq!(render_to_string(wide, 1), "a\n界\nb");
        assert_eq!(render_to_string(clipped, 1), "a\n\nb");
        let viewport = mount(wide).layout(1, 3);
        assert_eq!(viewport.plain(), "a\n\nb");
        assert!(viewport.rows.iter().all(|row| row.len() == 1));
        assert_eq!(render_to_string(oversized, 6), "A     B");
        assert_eq!(mount(oversized).layout(6, 1).plain(), "A");
    }

    // [spec:dtui:req:ink.layout.custom/test]
    #[test]
    fn border_patterns_keep_single_cell_insets() -> Result<(), String> {
        struct Panel {
            width: usize,
            rendered: String,
            client: (usize, usize),
        }
        fn render(width: usize) -> Panel {
            fn app() -> Element {
                let parts = BorderStyle {
                    top_left: "AA",
                    top: "ab",
                    top_right: "TT",
                    right: "rt",
                    bottom_right: "RB",
                    bottom: "=-",
                    bottom_left: "BL",
                    left: "lt",
                };
                rsx! { row { border_style: parts, height: 4, text { "x" } } }
            }
            let tree = mount(app);
            let frame = tree.layout(width, 4);
            let size = frame.measure(tree.roots()[0]).unwrap();
            Panel {
                width,
                rendered: render_to_string(app, width),
                client: (size.client_width, size.client_height),
            }
        }
        fn check(
            Panel {
                width,
                rendered,
                client,
            }: Panel,
        ) -> Result<(), String> {
            let expected = match width {
                5 => "AAabababTT\nlx  rt\nlt  rt\nBL=-=-=-RB",
                2 => "AATT\nlxt\nlrt\nBLRB",
                _ => return Err(format!("unexpected width {width}")),
            };
            if rendered != expected || client != (width - 2, 2) {
                return Err(format!("invalid border {rendered:?}, client {client:?}"));
            }
            Ok(())
        }
        check(render(5))?;
        check(render(2))
    }

    #[test]
    fn nested_padding_and_viewport_limit() {
        fn app() -> Element {
            rsx! { column { padding: 1, border_style: "single", text { "a bcdefgh" } } }
        }
        let tree = mount(app);
        assert_eq!(
            tree.layout(8, 7).plain(),
            "┌──────┐\n│      │\n│ a    │\n│ bcde │\n│ fgh  │\n│      │\n└──────┘"
        );
        assert_eq!(tree.layout(8, 3).plain(), "┌──────┐\n│      │\n│ a    │");
        assert!(tree.layout(8, 0).rows.is_empty());
    }

    #[test]
    fn percentages_gaps_and_alignment() {
        fn app() -> Element {
            rsx! {
                row { gap: 1,
                    row { width: "50%", justify_content: "center", text { "a" } }
                    row { flex_grow: 1, justify_content: "flex-end", text { "b" } }
                }
            }
        }
        assert_eq!(render_to_string(app, 12), "  a        b");
    }

    #[test]
    fn text_background_stops_at_the_last_glyph() {
        fn app() -> Element {
            rsx! {
                column { background_color: "green",
                    text { background_color: "red", "A " text { background_color: "yellow", "B" } "C" }
                }
                text { background_color: "blue", "D" }
            }
        }
        let frame = mount(app).layout(6, 2);
        let backgrounds = |row: usize| {
            frame.rows[row]
                .iter()
                .map(|cell| cell.style.background.as_deref())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            backgrounds(0),
            ["red", "red", "yellow", "red", "green", "green"].map(Some)
        );
        assert_eq!(backgrounds(1), [Some("blue"), None, None, None, None, None]);
    }

    #[test]
    fn nested_colors_restore_the_parent_style() {
        fn app() -> Element {
            rsx! {
                text { color: "red", "a" text { color: "blue", bold: true, "b" } "c" }
            }
        }
        assert_eq!(
            render_string(app, 4, Depth::TrueColor).unwrap(),
            "\x1b[31ma\x1b[1m\x1b[34mb\x1b[22m\x1b[31mc\x1b[39m"
        );
    }

    #[test]
    fn embedded_sgr_wraps_without_visible_parameters() {
        fn app() -> Element {
            rsx! { text { "\x1b[31mred\x1b[0m\x1b[2J!" } }
        }
        let frame = mount(app).layout(2, 4);
        assert_eq!(frame.plain(), "re\nd!");
        assert_eq!(frame.rows[1][0].style.color.as_deref(), Some("red"));
        assert_eq!(frame.rows[1][1].style, TextStyle::default());
        assert_eq!(
            render_string(app, 2, Depth::Plain).unwrap(),
            "\x1b[31mre\x1b[39m\n\x1b[31md\x1b[39m!"
        );
    }

    #[test]
    fn nested_transform_runs_before_wrapping() {
        fn label(s: &str, i: usize) -> String {
            format!("{i}{}", s.to_uppercase())
        }
        fn app() -> Element {
            rsx! {
                text { wrap: "hard", "a"
                    transform { transform_line: AttributeValue::any_value(label as crate::LineTransform),
                        "cat" newline {} "dog"
                    }
                    "z"
                }
            }
        }
        assert_eq!(render_to_string(app, 3), "a0C\nAT\n1DO\nGz");
    }

    #[test]
    fn transform_receives_line_numbers_before_clipping() {
        fn label(s: &str, i: usize) -> String {
            format!("{i}{s}")
        }
        fn app() -> Element {
            rsx! {
                column { overflow: "hidden", height: 1, content_offset_y: 1,
                    column { height: 3, flex_shrink: 0,
                        transform { transform_line: AttributeValue::any_value(label as crate::LineTransform), "a\nb\nc" }
                    }
                }
            }
        }
        assert_eq!(render_to_string(app, 5), "1b");
    }
}
