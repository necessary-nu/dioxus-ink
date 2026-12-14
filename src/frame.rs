use crate::ansi::Depth;
use crate::tree::{Node, NodeId};
use std::collections::{BTreeMap, HashMap};
use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hyperlink {
    pub uri: String,
    pub params: String,
    pub(crate) st: bool,
}

impl Hyperlink {
    pub fn new(uri: impl Into<String>) -> Self {
        Self {
            uri: uri.into(),
            params: String::new(),
            st: false,
        }
    }

    pub fn with_params(uri: impl Into<String>, params: impl Into<String>) -> Self {
        Self {
            uri: uri.into(),
            params: params.into(),
            st: false,
        }
    }

    pub(crate) fn open(&self) -> String {
        let end = if self.st { "\x1b\\" } else { "\x07" };
        format!("\x1b]8;{};{}{end}", self.params, self.uri)
    }

    pub(crate) fn close(&self) -> &'static str {
        if self.st {
            "\x1b]8;;\x1b\\"
        } else {
            "\x1b]8;;\x07"
        }
    }
}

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
    pub link: Option<Hyperlink>,
}

impl TextStyle {
    pub(crate) fn without_link(&self) -> Self {
        Self {
            link: None,
            ..self.clone()
        }
    }

    pub(crate) fn same_sgr(&self, other: &Self) -> bool {
        self.color == other.color
            && self.background == other.background
            && self.bold == other.bold
            && self.dim == other.dim
            && self.italic == other.italic
            && self.underline == other.underline
            && self.strikethrough == other.strikethrough
            && self.inverse == other.inverse
    }

    pub(crate) fn has_sgr(&self) -> bool {
        self.color.is_some()
            || self.background.is_some()
            || self.bold
            || self.dim
            || self.italic
            || self.underline
            || self.strikethrough
            || self.inverse
    }

    pub(crate) fn from_text_node(node: &Node, inherited_bg: Option<String>, depth: Depth) -> Self {
        if depth == Depth::Plain {
            return Self::default();
        }
        Self {
            color: node.string("color").and_then(|value| depth.resolve(value)),
            background: node
                .string("background_color")
                .and_then(|value| depth.resolve(value))
                .or(inherited_bg),
            bold: node.flag("bold", false),
            dim: node.flag("dim_color", false),
            italic: node.flag("italic", false),
            underline: node.flag("underline", false),
            strikethrough: node.flag("strikethrough", false),
            inverse: node.flag("inverse", false),
            link: None,
        }
    }

    pub(crate) fn inherit(&self, node: &Node, depth: Depth) -> Self {
        if depth == Depth::Plain {
            return Self::default();
        }
        let color = |name, parent: &Option<String>| {
            node.string(name)
                .and_then(|value| depth.resolve(value))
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
            link: self.link.clone(),
        }
    }

    pub(crate) fn border(node: &Node, side: &str, depth: Depth) -> Self {
        if depth == Depth::Plain {
            return Self::default();
        }
        let color = |key| {
            node.string(&format!("border_{side}_{key}"))
                .or_else(|| node.string(&format!("border_{key}")))
                .and_then(|value| depth.resolve(value))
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

impl Metrics {
    /// Returns true if the 0-based `(x, y)` terminal cell falls inside this box.
    pub fn contains(&self, x: usize, y: usize) -> bool {
        let x = x as i32;
        let y = y as i32;
        x >= self.x
            && y >= self.y
            && x < self.x.saturating_add(self.width as i32)
            && y < self.y.saturating_add(self.height as i32)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Clip {
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
}

#[derive(Default, Debug, Clone)]
pub struct Frame {
    pub rows: Vec<Vec<Cell>>,
    pub graphics: Vec<crate::GraphicPlacement>,
    pub(crate) metrics: HashMap<NodeId, Metrics>,
    pub(crate) overflow: BTreeMap<(usize, usize), Cell>,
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

    // Ink string rows include writes beyond the layout width, omitting unwritten
    // gaps. Keep those cells sparse until overlapping writes have been resolved.
    fn cell_mut(&mut self, x: usize, y: usize) -> &mut Cell {
        self.rows[y]
            .get_mut(x)
            .unwrap_or_else(|| self.overflow.entry((y, x)).or_default())
    }

    pub(crate) fn finish(mut self) -> Self {
        for ((y, _), cell) in std::mem::take(&mut self.overflow) {
            self.rows[y].push(cell);
        }
        self
    }

    // [spec:dtui:req:ink.layout.scroll]
    pub(crate) fn put(&mut self, clip: Clip, x: i32, y: i32, symbol: &str, style: &TextStyle) {
        let width = symbol.width();
        if width == 0 || y < clip.top || y >= clip.bottom {
            return;
        }
        let end = x as i64 + width as i64;
        if end <= clip.left as i64 || x >= clip.right {
            return;
        }
        if x < clip.left || end > clip.right as i64 {
            let visible_start = x.max(clip.left);
            let visible_end = end.min(clip.right as i64) as i32;
            for col in visible_start..visible_end {
                self.put(clip, col, y, " ", style);
            }
            return;
        }
        let y = y as usize;
        let x = x as usize;
        // An overstrike on either half clears the old glyph while keeping its style.
        if x > 0 && self.cell_mut(x, y).symbol.is_empty() {
            let cell = self.cell_mut(x - 1, y);
            cell.symbol.clear();
            cell.symbol.push(' ');
        }
        if self.cell_mut(x + width - 1, y).symbol.width() == 2 {
            let cell = self.cell_mut(x + width, y);
            cell.symbol.clear();
            cell.symbol.push(' ');
        }
        for col in x..x + width {
            let cell = self.cell_mut(col, y);
            cell.symbol.clear();
            cell.style.clone_from(style);
        }
        self.cell_mut(x, y).symbol.push_str(symbol);
    }
}
