use crate::{
    TextStyle,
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

pub(crate) struct Text {
    lines: Vec<Line>,
    wrap: String,
    transform: Option<LineTransform>,
}

fn flatten(
    tree: &TerminalTree,
    id: NodeId,
    parent: &TextStyle,
    value: &mut String,
    spans: &mut Vec<(usize, TextStyle)>,
) {
    let node = &tree[id];
    let style = parent.inherit(node);
    if node.string("display") == Some("none") {
        return;
    }
    match &node.kind {
        Kind::Text(s) => value.extend(
            s.chars()
                .filter(|c| !c.is_control() || matches!(c, '\t' | '\n')),
        ),
        _ if node.tag() == Some("newline") => {
            value.push_str(&"\n".repeat(node.number("count").unwrap_or(1.) as usize))
        }
        _ => {
            for &child in &node.children {
                flatten(tree, child, &style, value, spans);
            }
            return;
        }
    }
    spans.push((value.len(), style));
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
    pub fn new(tree: &TerminalTree, id: NodeId, parent: &TextStyle) -> Self {
        let mut content = String::new();
        let mut spans = Vec::new();
        // Segment after joining spans so a style boundary cannot split a grapheme.
        flatten(tree, id, parent, &mut content, &mut spans);
        let transform = match tree[id].attr("transform_line") {
            Some(AttributeValue::Any(v)) => {
                v.as_ref().as_any().downcast_ref::<LineTransform>().copied()
            }
            _ => None,
        };
        Self {
            lines: split(&content, &spans),
            wrap: tree[id].string("wrap").unwrap_or("wrap").into(),
            transform,
        }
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
                let input: String = line.iter().map(|g| g.value.as_str()).collect();
                let style = line.first().map(|g| g.style.clone()).unwrap_or_default();
                let result: String = transform(&input, i)
                    .chars()
                    .filter(|c| !c.is_control())
                    .collect();
                if result.is_empty() {
                    return vec![vec![]];
                }
                split(&result, &[(result.len(), style)])
            })
            .collect()
    }

    fn wrap_lines(&self, width: usize) -> Vec<Line> {
        let mut out = vec![];
        for line in &self.lines {
            if columns(line) <= width {
                out.push(line.clone());
            } else if self.wrap.starts_with("truncate") {
                out.push(truncate(line, width, &self.wrap));
            } else if width == 0 {
                out.push(line.clone());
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

fn truncate(line: &[Glyph], width: usize, mode: &str) -> Line {
    if width == 0 {
        return vec![];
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
