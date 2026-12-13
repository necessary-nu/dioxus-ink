use crate::{
    Frame, Hyperlink, TextStyle,
    ansi::{Depth, parse_runs_with_link},
    frame::Clip,
    tree::{Kind, NodeId, TerminalTree},
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

mod transform;
pub(crate) use transform::{ExplicitClip, TransformFn};
pub use transform::{IntoLineTransform, LineTransform, TextTransform};

#[derive(Clone)]
pub(crate) struct Glyph {
    pub value: String,
    pub style: TextStyle,
    pub width: usize,
    pub link_opened: bool,
}

pub(crate) type Line = Vec<Glyph>;

#[derive(Default, Clone, Copy)]
pub(crate) struct Subcell {
    zero: bool,
    smallest_positive: Option<f32>,
}

impl Subcell {
    pub fn record(&mut self, width: f32, cells: usize) {
        if cells == 0 {
            self.zero = true;
        } else if width > 0. {
            self.smallest_positive =
                Some(self.smallest_positive.map_or(width, |old| old.min(width)));
        }
    }
}

pub(crate) struct Text {
    node_id: Option<NodeId>,
    parent_bg: Option<String>,
    depth: Depth,
    has_nested_transform: bool,
    lines: Vec<Line>,
    base: TextStyle,
    subcell: Subcell,
    row_truncation: bool,
    wrap: String,
    transform: Option<TransformFn>,
}

fn squash_node(
    tree: &TerminalTree,
    id: NodeId,
    inherited_bg: Option<&str>,
    depth: Depth,
) -> (String, bool) {
    let node = &tree[id];
    if node.string("display") == Some("none") {
        return (String::new(), false);
    }
    match &node.kind {
        Kind::Text(s) => (s.replace("\r\n", "\n"), false),
        _ if node.tag() == Some("newline") => (
            "\n".repeat(node.number("count").unwrap_or(1.) as usize),
            false,
        ),
        _ => {
            let child_bg = if node.tag() == Some("text") && depth != Depth::Plain {
                node.string("background_color")
                    .and_then(|value| depth.resolve(value))
                    .or_else(|| inherited_bg.map(str::to_owned))
            } else {
                inherited_bg.map(str::to_owned)
            };
            let mut text = String::new();
            let mut has_nested = false;
            for &child in &node.children {
                let (part, nested) = squash_node(tree, child, child_bg.as_deref(), depth);
                text.push_str(&part);
                has_nested |= nested;
            }
            if !text.is_empty() {
                if node.tag() == Some("text") {
                    let style = TextStyle::from_text_node(node, child_bg, depth);
                    if style.has_sgr() {
                        text = text
                            .split('\n')
                            .map(|line| transform::wrap_sgr_line(line, &style))
                            .collect::<Vec<_>>()
                            .join("\n");
                    }
                } else if let Some(line_transform) = TransformFn::from_node(node) {
                    has_nested = true;
                    text = text
                        .split('\n')
                        .enumerate()
                        .map(|(i, line)| line_transform.apply(line, i))
                        .collect::<Vec<_>>()
                        .join("\n");
                }
            }
            (text, has_nested)
        }
    }
}

fn squash_root(
    tree: &TerminalTree,
    id: NodeId,
    parent_bg: Option<&str>,
    depth: Depth,
) -> (Vec<Line>, TextStyle, bool) {
    let node = &tree[id];
    if node.string("display") == Some("none") {
        return (Vec::new(), TextStyle::default(), false);
    }
    if node.tag() == Some("newline") {
        let raw = "\n".repeat(node.number("count").unwrap_or(1.) as usize);
        let style = TextStyle::default();
        return (
            split(&raw, &[(raw.len(), style.clone(), false)]),
            style,
            false,
        );
    }
    let is_text = node.tag() == Some("text");
    let child_bg = if is_text && depth != Depth::Plain {
        node.string("background_color")
            .and_then(|value| depth.resolve(value))
            .or_else(|| parent_bg.map(str::to_owned))
    } else {
        parent_bg.map(str::to_owned)
    };
    let mut raw = String::new();
    let mut has_nested = false;
    for &child in &node.children {
        let (part, nested) = squash_node(tree, child, child_bg.as_deref(), depth);
        raw.push_str(&part);
        has_nested |= nested;
    }
    let base = if is_text {
        TextStyle::from_text_node(node, child_bg, depth)
    } else {
        TextStyle::default()
    };
    let mut value = String::new();
    let mut spans = Vec::new();
    let mut active_link = None;
    let mut link_opened = false;
    // Segment after joining spans so a style boundary cannot split a grapheme.
    parse_runs_with_link(
        &raw,
        &base,
        &mut active_link,
        &mut link_opened,
        |segment, style, opened| {
            value.push_str(segment);
            spans.push((value.len(), style.clone(), opened));
        },
    );
    (split(&value, &spans), base, has_nested)
}

pub(crate) fn split(value: &str, spans: &[(usize, TextStyle, bool)]) -> Vec<Line> {
    if value.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![vec![]];
    let mut col = 0;
    let mut last_span = usize::MAX;
    let mut pending_open = false;
    for (offset, g) in value.grapheme_indices(true) {
        let span_idx = spans.partition_point(|(end, _, _)| *end <= offset);
        if span_idx != last_span {
            last_span = span_idx;
            pending_open = spans[span_idx].2;
        }
        if g == "\n" {
            lines.push(vec![]);
            col = 0;
            pending_open = false;
            continue;
        }
        let style = &spans[span_idx].1;
        let (g, n) = if g == "\t" {
            (" ", 8 - col % 8)
        } else {
            (g, 1)
        };
        let width = g.width();
        if width > 0 {
            let line = lines.last_mut().unwrap();
            for i in 0..n {
                line.push(Glyph {
                    value: g.into(),
                    style: style.clone(),
                    width,
                    link_opened: i == 0 && std::mem::take(&mut pending_open),
                });
            }
            col += width * n;
        }
    }
    lines
}

impl Text {
    pub(crate) fn reader(value: String, wrap: Option<&str>) -> Self {
        Self {
            node_id: None,
            parent_bg: None,
            depth: Depth::Plain,
            has_nested_transform: false,
            subcell: Subcell::default(),
            base: TextStyle::default(),
            row_truncation: false,
            lines: split(&value, &[(value.len(), TextStyle::default(), false)]),
            wrap: wrap.unwrap_or("wrap").to_owned(),
            transform: None,
        }
    }

    pub fn new(tree: &TerminalTree, id: NodeId, parent: &TextStyle, depth: Depth) -> Self {
        let parent_bg = parent.background.clone();
        let (lines, base, has_nested_transform) =
            squash_root(tree, id, parent_bg.as_deref(), depth);
        Self {
            node_id: Some(id),
            parent_bg,
            depth,
            has_nested_transform,
            lines,
            base,
            subcell: tree.subcell.borrow().get(&id).copied().unwrap_or_default(),
            row_truncation: tree[id]
                .string("wrap")
                .is_some_and(|s| s.starts_with("truncate"))
                && tree[id]
                    .parent
                    .is_some_and(|p| tree[p].direction().starts_with("row")),
            wrap: tree[id].string("wrap").unwrap_or("wrap").into(),
            transform: TransformFn::from_node(&tree[id]),
        }
    }

    // Yoga can reuse measurements whose constraints round to the same cell.
    // A row's truncated text also needs its previous flex basis to fit.
    pub fn cell_limit(&self, width: f32) -> usize {
        if width < 0.5 {
            if self
                .subcell
                .smallest_positive
                .is_some_and(|min| !self.row_truncation || width >= min)
            {
                return 1;
            }
            if self.subcell.zero {
                return 0;
            }
        }
        width.ceil() as usize
    }

    pub fn measure(&self, width: usize) -> (usize, usize) {
        let lines = self.wrap_lines(&self.lines, width);
        let mut measured = lines.iter().map(|line| columns(line)).max().unwrap_or(0);
        if self.wrap.starts_with("truncate") && self.lines.iter().any(|line| columns(line) > width)
        {
            measured = width;
        }
        (measured, lines.len())
    }

    pub(crate) fn refresh_nested(&mut self, tree: &TerminalTree) {
        if !self.has_nested_transform {
            return;
        }
        if let Some(id) = self.node_id {
            let (fresh, _, _) = squash_root(tree, id, self.parent_bg.as_deref(), self.depth);
            self.lines = fresh;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint_into(
        &self,
        width: usize,
        x: i32,
        y: i32,
        clip: Clip,
        frame_clip: Clip,
        explicit_clip: ExplicitClip,
        frame: &mut Frame,
    ) {
        let painted_lines = self.wrap_lines(&self.lines, width);
        if let Some(transform) = &self.transform {
            transform::paint_transformed(
                painted_lines,
                transform,
                x,
                y,
                frame_clip,
                explicit_clip,
                frame,
            );
            return;
        }
        for (i, line) in painted_lines.into_iter().enumerate() {
            let mut col = x;
            for g in line {
                frame.put(clip, col, y + i as i32, &g.value, &g.style);
                col += g.width as i32;
            }
        }
    }

    // [spec:dtui:req:ink.text.width]
    // [spec:dtui:req:ink.text.links]
    fn wrap_lines(&self, source: &[Line], width: usize) -> Vec<Line> {
        if width == 0 {
            if !self.wrap.starts_with("truncate") {
                return source.to_vec();
            }
            // Truncation leaves only explicit newlines. An empty string has no height.
            return if source.len() > 1 {
                vec![vec![]; source.len()]
            } else {
                vec![]
            };
        }
        let mut out = vec![];
        let mut bel_carry = None;
        for line in source {
            if self.wrap.starts_with("truncate") {
                if columns(line) <= width {
                    out.push(line.clone());
                } else {
                    out.push(truncate(line, width, &self.wrap, &self.base));
                }
                continue;
            }
            let start = out.len();
            if columns(line) <= width {
                out.push(line.clone());
            } else {
                wrap(line, width, self.wrap == "hard", &mut out);
            }
            normalize_wrapped_links(&mut out[start..], &mut bel_carry);
        }
        out
    }
}

// Ink's wrap-ansi reopens hyperlinks across wrapped breaks with BEL, so an ST
// link opened on a wrapped line switches to BEL on continuation rows and on
// subsequent explicit lines until closed or replaced.
fn normalize_wrapped_links(rows: &mut [Line], bel_carry: &mut Option<Hyperlink>) {
    let wrapped = rows.len() > 1;
    let mut opened_on_line: Option<Hyperlink> = None;
    for (row_idx, row) in rows.iter_mut().enumerate() {
        for glyph in row.iter_mut() {
            if glyph.link_opened {
                *bel_carry = None;
                opened_on_line = glyph.style.link.clone();
            }
            let Some(link) = glyph.style.link.as_mut() else {
                *bel_carry = None;
                opened_on_line = None;
                continue;
            };
            if let Some(carried) = bel_carry.as_ref() {
                if link == carried {
                    link.st = false;
                    continue;
                }
                *bel_carry = None;
            }
            if wrapped && row_idx > 0 && opened_on_line.as_ref() == Some(link) && link.st {
                link.st = false;
            }
        }
    }
    if wrapped {
        if let Some(last_link) = rows
            .last()
            .and_then(|r| r.last())
            .and_then(|g| g.style.link.as_ref())
        {
            if let Some(opened) = opened_on_line.as_ref() {
                if opened.st && opened.uri == last_link.uri && opened.params == last_link.params {
                    *bel_carry = Some(opened.clone());
                }
            }
        }
    }
}

pub(crate) fn columns(line: &[Glyph]) -> usize {
    line.iter().map(|g| g.width).sum()
}

fn wrap(line: &[Glyph], width: usize, hard: bool, out: &mut Vec<Line>) {
    let mut start = 0;
    let mut used = 0;
    for (i, g) in line.iter().enumerate() {
        let word_start = !hard && i > 0 && line[i - 1].value == " " && g.value != " ";
        let break_word = if word_start {
            let word: usize = line[i..]
                .iter()
                .take_while(|v| v.value != " ")
                .map(|v| v.width)
                .sum();
            (used + word).div_ceil(width) > word.div_ceil(width)
        } else {
            false
        };
        if used > 0 && (break_word || used + g.width > width) {
            out.push(line[start..i].to_vec());
            start = i;
            used = 0;
        }
        used += g.width;
    }
    out.push(line[start..].to_vec());
}

pub(crate) fn wrap_spoken(lines: Vec<String>, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut output = Vec::new();
    for line in lines {
        if !line.contains('\t') && line.width() <= width {
            output.push(line);
            continue;
        }
        let mut rows = Vec::new();
        for glyphs in split(&line, &[(line.len(), TextStyle::default(), false)]) {
            wrap(&glyphs, width, false, &mut rows);
        }
        output.extend(
            rows.into_iter()
                .map(|row| row.into_iter().map(|g| g.value).collect::<String>()),
        );
    }
    output
}

fn truncate(line: &[Glyph], width: usize, mode: &str, base: &TextStyle) -> Line {
    if width == 1 {
        return vec![Glyph {
            value: "…".into(),
            width: 1,
            style: base.without_link(),
            link_opened: false,
        }];
    }
    let mut left = match mode {
        "truncate-start" => 0,
        "truncate-middle" => width / 2,
        _ => width - 1,
    };
    let mut right = width - 1 - left;
    let mut fits = |g: &&Glyph| {
        if g.width > left {
            return false;
        }
        left -= g.width;
        true
    };
    let mut result: Line = line.iter().take_while(&mut fits).cloned().collect();
    let mut tail = line.len();
    while tail > 0 && line[tail - 1].width <= right {
        tail -= 1;
        right -= line[tail].width;
    }
    let ellipsis_style = match mode {
        "truncate-start" => line.get(tail).map_or(base, |g| &g.style).without_link(),
        "truncate-middle" => base.without_link(),
        _ => result.last().map_or(base, |g| &g.style).without_link(),
    };
    result.push(Glyph {
        value: "…".into(),
        width: 1,
        style: ellipsis_style,
        link_opened: false,
    });
    result.extend_from_slice(&line[tail..]);
    result
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    // [spec:dtui:req:ink.text.width/test]
    #[test]
    fn subcell_widths_preserve_text_and_line_heights() -> Result<(), String> {
        struct Sample {
            width: f64,
            mode: &'static str,
            cells: String,
            widths: [usize; 2],
            heights: [usize; 2],
        }

        fn inspect(width: f64, mode: &'static str) -> Sample {
            fn app((width, mode): (f64, &'static str)) -> Element {
                rsx! {
                    column { width,
                        text { wrap: mode, "界a\nb" }
                        text { wrap: mode, "xy" }
                    }
                }
            }
            let mut tree = TerminalTree::default();
            VirtualDom::new_with_props(app, (width, mode)).rebuild(&mut tree);
            let frame = tree.layout(20, 10);
            let children = &tree[tree.roots()[0]].children;
            let bounds = [0, 1].map(|i| frame.measure(children[i]).unwrap());
            Sample {
                width,
                mode,
                cells: frame.plain(),
                widths: bounds.map(|m| m.width),
                heights: bounds.map(|m| m.height),
            }
        }

        fn check(
            Sample {
                width,
                mode,
                cells,
                widths,
                heights,
            }: Sample,
        ) -> Result<(), String> {
            let expected = match (width == 0., mode.starts_with("truncate")) {
                (true, false) => ("界a\nb\nxy", [2, 1]),
                (true, true) => ("\n", [2, 0]),
                (false, false) => ("界\na\nb\nx\ny", [3, 2]),
                (false, true) => ("…\nb\n…", [2, 1]),
            };
            if (cells.as_str(), heights) != expected || widths != [usize::from(width > 0.); 2] {
                return Err(format!(
                    "{mode} at {width} yielded {cells:?}, {widths:?} by {heights:?}"
                ));
            }
            Ok(())
        }

        for mode in [
            "wrap",
            "hard",
            "truncate",
            "truncate-start",
            "truncate-middle",
            "truncate-end",
        ] {
            for width in [0., 0.001, 0.25, 0.5, 0.75, 1.] {
                check(inspect(width, mode))?;
            }
        }
        Ok(())
    }
}
