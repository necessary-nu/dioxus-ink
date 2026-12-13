use crate::{
    TextStyle,
    ansi::{Depth, parse_runs, styled_string},
    tree::{Kind, NodeId, TerminalTree},
};
use dioxus_core::dioxus_vdom::AttributeValue;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub type LineTransform = fn(&str, usize) -> String;

#[derive(Clone)]
pub(crate) struct Glyph {
    pub value: String,
    pub style: TextStyle,
    pub width: usize,
}

type Line = Vec<Glyph>;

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
    lines: Vec<Line>,
    subcell: Subcell,
    row_truncation: bool,
    wrap: String,
    transform: Option<LineTransform>,
}

fn transform_for(tree: &TerminalTree, id: NodeId) -> Option<LineTransform> {
    match tree[id].attr("transform_line") {
        Some(AttributeValue::Any(v)) => {
            v.as_ref().as_any().downcast_ref::<LineTransform>().copied()
        }
        _ => None,
    }
}

#[derive(Default)]
struct Inline {
    value: String,
    spans: Vec<(usize, TextStyle)>,
}

impl Inline {
    fn append(&mut self, input: &str, base: &TextStyle) {
        parse_runs(input, base, |value, style| {
            self.value.push_str(value);
            self.spans.push((self.value.len(), style.clone()));
        });
    }

    fn flatten(&mut self, tree: &TerminalTree, id: NodeId, parent: &TextStyle, depth: Depth) {
        let node = &tree[id];
        if node.string("display") == Some("none") {
            return;
        }
        let style = parent.inherit(node, depth);
        match &node.kind {
            Kind::Text(s) => self.append(s, &style),
            _ if node.tag() == Some("newline") => {
                self.append(
                    &"\n".repeat(node.number("count").unwrap_or(1.) as usize),
                    &style,
                );
            }
            _ => {
                for &child in &node.children {
                    if let Some(transform) = transform_for(tree, child) {
                        // A nested transform sees explicit lines before the enclosing text wraps.
                        let mut nested = Inline::default();
                        nested.flatten(tree, child, &TextStyle::default(), depth);
                        if !nested.value.is_empty() {
                            let mut start = 0;
                            let input = styled_string(nested.spans.iter().map(|(end, style)| {
                                let segment = &nested.value[start..*end];
                                start = *end;
                                (segment, style)
                            }));
                            for (i, line) in input.split('\n').enumerate() {
                                if i > 0 {
                                    self.append("\n", &style);
                                }
                                self.append(&transform(line, i), &style);
                            }
                        }
                    } else {
                        self.flatten(tree, child, &style, depth);
                    }
                }
            }
        }
    }
}

fn split(value: &str, spans: &[(usize, TextStyle)]) -> Vec<Line> {
    if value.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![vec![]];
    let mut col = 0;
    for (offset, g) in value.grapheme_indices(true) {
        if g == "\n" {
            lines.push(vec![]);
            col = 0;
            continue;
        }
        let style = &spans[spans.partition_point(|(end, _)| *end <= offset)].1;
        let (g, n) = if g == "\t" {
            (" ", 8 - col % 8)
        } else {
            (g, 1)
        };
        let width = g.width();
        if width > 0 {
            lines.last_mut().unwrap().extend(std::iter::repeat_n(
                Glyph {
                    value: g.into(),
                    style: style.clone(),
                    width,
                },
                n,
            ));
            col += width * n;
        }
    }
    lines
}

impl Text {
    pub(crate) fn reader(value: String, wrap: Option<&str>) -> Self {
        Self {
            subcell: Subcell::default(),
            row_truncation: false,
            lines: split(&value, &[(value.len(), TextStyle::default())]),
            wrap: wrap.unwrap_or("wrap").to_owned(),
            transform: None,
        }
    }

    pub fn new(tree: &TerminalTree, id: NodeId, parent: &TextStyle, depth: Depth) -> Self {
        let mut content = Inline::default();
        // Segment after joining spans so a style boundary cannot split a grapheme.
        content.flatten(tree, id, parent, depth);
        Self {
            lines: split(&content.value, &content.spans),
            subcell: tree.subcell.borrow().get(&id).copied().unwrap_or_default(),
            row_truncation: tree[id]
                .string("wrap")
                .is_some_and(|s| s.starts_with("truncate"))
                && tree[id]
                    .parent
                    .is_some_and(|p| tree[p].direction().starts_with("row")),
            wrap: tree[id].string("wrap").unwrap_or("wrap").into(),
            transform: transform_for(tree, id),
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
        let lines = self.wrap_lines(width);
        let mut measured = lines.iter().map(|line| columns(line)).max().unwrap_or(0);
        if self.wrap.starts_with("truncate") && self.lines.iter().any(|line| columns(line) > width)
        {
            measured = width;
        }
        (measured, lines.len())
    }

    pub fn paint_lines(&self, width: usize) -> Vec<Line> {
        let lines = self.wrap_lines(width);
        let Some(transform) = self.transform else {
            return lines;
        };
        lines
            .into_iter()
            .enumerate()
            .flat_map(|(i, line)| {
                let input = styled_string(line.iter().map(|g| (g.value.as_str(), &g.style)));
                let mut result = Inline::default();
                result.append(&transform(&input, i), &TextStyle::default());
                if result.value.is_empty() {
                    return vec![vec![]];
                }
                split(&result.value, &result.spans)
            })
            .collect()
    }

    // [spec:dtui:req:ink.text.width]
    fn wrap_lines(&self, width: usize) -> Vec<Line> {
        if width == 0 {
            if !self.wrap.starts_with("truncate") {
                return self.lines.clone();
            }
            // Truncation leaves only explicit newlines. An empty string has no height.
            return if self.lines.len() > 1 {
                vec![vec![]; self.lines.len()]
            } else {
                vec![]
            };
        }
        let mut out = vec![];
        for line in &self.lines {
            if columns(line) <= width {
                out.push(line.clone());
            } else if self.wrap.starts_with("truncate") {
                out.push(truncate(line, width, &self.wrap));
            } else {
                wrap(line, width, self.wrap == "hard", &mut out);
            }
        }
        out
    }
}

fn columns(line: &[Glyph]) -> usize {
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
        for glyphs in split(&line, &[(line.len(), TextStyle::default())]) {
            wrap(&glyphs, width, false, &mut rows);
        }
        output.extend(
            rows.into_iter()
                .map(|row| row.into_iter().map(|g| g.value).collect::<String>()),
        );
    }
    output
}

fn truncate(line: &[Glyph], width: usize, mode: &str) -> Line {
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
    result.push(Glyph {
        value: "…".into(),
        width: 1,
        style: line[0].style.clone(),
    });
    let mut tail = line.len();
    while tail > 0 && line[tail - 1].width <= right {
        tail -= 1;
        right -= line[tail].width;
    }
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
