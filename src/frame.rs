use crate::tree::{Node, NodeId};
use std::collections::HashMap;
use unicode_width::UnicodeWidthStr;

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct TextStyle {
    pub color: Option<String>,
    pub background: Option<String>,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub inverse: bool,
}

impl TextStyle {
    pub(crate) fn inherit(&self, node: &Node) -> Self {
        let color = |name, parent: &Option<String>| {
            node.string(name)
                .map(str::to_owned)
                .or_else(|| parent.clone())
        };
        Self {
            color: color("color", &self.color),
            background: color("background_color", &self.background),
            bold: node.flag("bold", self.bold),
            dim: node.flag("dim_color", self.dim),
            italic: node.flag("italic", self.italic),
            underline: node.flag("underline", self.underline),
            strikethrough: node.flag("strikethrough", self.strikethrough),
            inverse: node.flag("inverse", self.inverse),
        }
    }

    pub(crate) fn border(node: &Node, side: &str) -> Self {
        let color = |key| {
            node.string(&format!("border_{side}_{key}"))
                .or_else(|| node.string(&format!("border_{key}")))
                .map(str::to_owned)
        };
        Self {
            color: color("color"),
            background: color("background_color"),
            dim: node.flag(
                &format!("border_{side}_dim_color"),
                node.flag("border_dim_color", false),
            ),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    /// An empty value marks the continuation of a wide grapheme.
    pub symbol: String,
    pub style: TextStyle,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            symbol: " ".into(),
            style: TextStyle::default(),
        }
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Metrics {
    pub x: i32,
    pub y: i32,
    pub width: usize,
    pub height: usize,
    pub client_width: usize,
    pub client_height: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct Clip {
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
}

#[derive(Default, Debug)]
pub struct Frame {
    pub rows: Vec<Vec<Cell>>,
    pub(crate) metrics: HashMap<NodeId, Metrics>,
}

impl Frame {
    /// Layout coordinates exclude scrolling offsets. Client size includes padding.
    pub fn measure(&self, id: NodeId) -> Option<Metrics> {
        self.metrics.get(&id).copied()
    }

    pub fn plain(&self) -> String {
        self.rows
            .iter()
            .map(|row| {
                let line: String = row.iter().map(|c| c.symbol.as_str()).collect();
                line.trim_end_matches(' ').to_owned()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub(crate) fn put(&mut self, clip: Clip, x: i32, y: i32, symbol: &str, style: &TextStyle) {
        let width = symbol.width();
        if width == 0
            || y < clip.top
            || y >= clip.bottom
            || x < clip.left
            || x as i64 + width as i64 > clip.right as i64
        {
            return;
        }
        let row = &mut self.rows[y as usize];
        let x = x as usize;
        // An overstrike on either half invalidates the entire old glyph.
        for col in x..x + width {
            if row[col].symbol.is_empty() && col > 0 {
                row[col - 1] = Cell::default();
            }
            if row[col].symbol.width() == 2 && col + 1 < row.len() {
                row[col + 1] = Cell::default();
            }
        }
        for cell in &mut row[x..x + width] {
            cell.symbol.clear();
            cell.style.clone_from(style);
        }
        row[x].symbol.push_str(symbol);
    }
}
