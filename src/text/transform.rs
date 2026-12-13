use crate::{
    Frame, TextStyle,
    ansi::{parse_runs_with_link, sgr_color, styled_string},
    frame::Clip,
    text::{Glyph, Line, columns, split},
    tree::Node,
};
use dioxus_core::dioxus_vdom::{AttributeValue, IntoAttributeValue};
use std::{cell::RefCell, fmt, rc::Rc};

pub type LineTransform = fn(&str, usize) -> String;

/// Stateful line transform callback for `transform { transform_line: ... }`.
/// Identity follows the underlying shared closure, so a newly created closure
/// triggers a VDOM attribute update on re-render while cloned handles match.
// [spec:dtui:req:ink.text.transforms]
#[derive(Clone)]
pub struct TextTransform(Rc<RefCell<dyn FnMut(&str, usize) -> String>>);

impl PartialEq for TextTransform {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for TextTransform {}

impl fmt::Debug for TextTransform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TextTransform(..)")
    }
}

impl<F: FnMut(&str, usize) -> String + 'static> From<F> for TextTransform {
    fn from(transform: F) -> Self {
        Self(Rc::new(RefCell::new(transform)))
    }
}

impl IntoAttributeValue for TextTransform {
    fn into_value(self) -> AttributeValue {
        AttributeValue::any_value(self)
    }
}

#[doc(hidden)]
pub enum TransformAttribute {}

#[doc(hidden)]
pub enum TransformValue {}

#[doc(hidden)]
pub enum OptionalTransformValue {}

#[doc(hidden)]
pub enum TransformClosure {}

#[doc(hidden)]
pub enum OptionalTransformClosure {}

/// Converts captured closures, [`TextTransform`], or raw [`AttributeValue`] into `transform_line`.
// [spec:dtui:req:ink.text.transforms]
pub trait IntoLineTransform<M> {
    fn into_transform_attribute(self) -> AttributeValue;
}

impl IntoLineTransform<TransformAttribute> for AttributeValue {
    fn into_transform_attribute(self) -> AttributeValue {
        self
    }
}

impl IntoLineTransform<TransformValue> for TextTransform {
    fn into_transform_attribute(self) -> AttributeValue {
        self.into_value()
    }
}

impl IntoLineTransform<OptionalTransformValue> for Option<TextTransform> {
    fn into_transform_attribute(self) -> AttributeValue {
        self.map_or(AttributeValue::None, IntoAttributeValue::into_value)
    }
}

impl<F: FnMut(&str, usize) -> String + 'static> IntoLineTransform<TransformClosure> for F {
    fn into_transform_attribute(self) -> AttributeValue {
        TextTransform::from(self).into_value()
    }
}

impl<F: FnMut(&str, usize) -> String + 'static> IntoLineTransform<OptionalTransformClosure>
    for Option<F>
{
    fn into_transform_attribute(self) -> AttributeValue {
        self.map(TextTransform::from)
            .map_or(AttributeValue::None, IntoAttributeValue::into_value)
    }
}

#[derive(Clone)]
pub(crate) enum TransformFn {
    Captured(TextTransform),
    Static(LineTransform),
}

impl TransformFn {
    pub(crate) fn from_node(node: &Node) -> Option<Self> {
        let AttributeValue::Any(value) = node.attr("transform_line")? else {
            return None;
        };
        let any = value.as_ref().as_any();
        if let Some(captured) = any.downcast_ref::<TextTransform>() {
            Some(Self::Captured(captured.clone()))
        } else {
            any.downcast_ref::<LineTransform>()
                .copied()
                .map(Self::Static)
        }
    }

    pub(crate) fn apply(&self, line: &str, index: usize) -> String {
        match self {
            Self::Captured(transform) => (transform.0.borrow_mut())(line, index),
            Self::Static(transform) => transform(line, index),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct ExplicitClip {
    pub x: Option<(i32, i32)>,
    pub y: Option<(i32, i32)>,
}

impl ExplicitClip {
    pub(crate) fn intersect_x(&mut self, left: i32, right: i32) {
        self.x = Some(match self.x {
            Some((a, b)) => (a.max(left), b.min(right)),
            None => (left, right),
        });
    }

    pub(crate) fn intersect_y(&mut self, top: i32, bottom: i32) {
        self.y = Some(match self.y {
            Some((a, b)) => (a.max(top), b.min(bottom)),
            None => (top, bottom),
        });
    }

    fn is_empty(self) -> bool {
        self.x.is_some_and(|(x1, x2)| x1 >= x2) || self.y.is_some_and(|(y1, y2)| y1 >= y2)
    }
}

// Wrap a single line in Ink's Text.js Chalk order while keeping nested resets
// and OSC 8 hyperlinks intact for enclosing transforms.
pub(crate) fn wrap_sgr_line(line: &str, style: &TextStyle) -> String {
    let mut out = line.to_owned();
    let wrap = |text: String, open: &str, close: &str, keep_close: bool| {
        let replacement = if keep_close {
            format!("{close}{open}")
        } else {
            open.to_owned()
        };
        format!("{open}{}{close}", text.replace(close, &replacement))
    };
    if style.dim {
        out = wrap(out, "\x1b[2m", "\x1b[22m", true);
    }
    if let Some(fg) = style.color.as_deref().and_then(|v| sgr_color(v, false)) {
        out = wrap(out, &format!("\x1b[{fg}m"), "\x1b[39m", false);
    }
    if let Some(bg) = style.background.as_deref().and_then(|v| sgr_color(v, true)) {
        out = wrap(out, &format!("\x1b[{bg}m"), "\x1b[49m", false);
    }
    if style.bold {
        out = wrap(out, "\x1b[1m", "\x1b[22m", true);
    }
    if style.italic {
        out = wrap(out, "\x1b[3m", "\x1b[23m", false);
    }
    if style.underline {
        out = wrap(out, "\x1b[4m", "\x1b[24m", false);
    }
    if style.strikethrough {
        out = wrap(out, "\x1b[9m", "\x1b[29m", false);
    }
    if style.inverse {
        out = wrap(out, "\x1b[7m", "\x1b[27m", false);
    }
    out
}

fn slice_line_to_columns(line: &[Glyph], from: usize, to: usize) -> Line {
    if from >= to {
        return Vec::new();
    }
    let mut result = Vec::new();
    let mut col = 0;
    for glyph in line {
        let start = col;
        col += glyph.width;
        if col <= from {
            continue;
        }
        if start >= to {
            break;
        }
        if glyph.width > 1 && (start < from || col > to) {
            result.push(Glyph {
                value: " ".into(),
                style: glyph.style.clone(),
                width: 1,
                link_opened: glyph.link_opened,
            });
        } else {
            result.push(glyph.clone());
        }
    }
    result
}

// Ink clips write operations before running outer transforms and then writes
// the transformed row into the frame without re-clipping to the overflow box.
// [spec:dtui:req:ink.text.transforms]
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_transformed(
    mut lines: Vec<Line>,
    transform: &TransformFn,
    base_x: i32,
    base_y: i32,
    frame_clip: Clip,
    explicit_clip: ExplicitClip,
    frame: &mut Frame,
) {
    if lines.is_empty() {
        return;
    }
    let mut x = base_x;
    let mut y = base_y;
    if explicit_clip.x.is_some() || explicit_clip.y.is_some() {
        if explicit_clip.is_empty() {
            return;
        }
        if let Some((x1, x2)) = explicit_clip.x {
            let widest = lines.iter().map(|line| columns(line)).max().unwrap_or(0) as i32;
            if x + widest < x1 || x > x2 {
                return;
            }
        }
        if let Some((y1, y2)) = explicit_clip.y {
            let height = lines.len() as i32;
            if y + height < y1 || y > y2 {
                return;
            }
        }
        if let Some((x1, x2)) = explicit_clip.x {
            for line in &mut lines {
                let from = if x < x1 { (x1 - x) as usize } else { 0 };
                let width = columns(line) as i32;
                let to = if x + width > x2 {
                    (x2 - x).max(0) as usize
                } else {
                    width as usize
                };
                *line = slice_line_to_columns(line, from, to);
            }
            if x < x1 {
                x = x1;
            }
        }
        if let Some((y1, y2)) = explicit_clip.y {
            let from = if y < y1 { (y1 - y) as usize } else { 0 };
            let height = lines.len() as i32;
            let to = if y + height > y2 {
                (y2 - y).max(0) as usize
            } else {
                height as usize
            };
            lines = if from < to && from < lines.len() {
                lines[from..to.min(lines.len())].to_vec()
            } else {
                Vec::new()
            };
            if y < y1 {
                y = y1;
            }
        }
    }
    let plain = TextStyle::default();
    for (index, line) in lines.into_iter().enumerate() {
        let row_y = y + index as i32;
        if row_y < frame_clip.top || row_y >= frame_clip.bottom {
            continue;
        }
        let line_index = (index as i32 + y - base_y) as usize;
        let input = styled_string(line.iter().map(|g| (g.value.as_str(), &g.style)));
        let returned = transform.apply(&input, line_index);
        let mut value = String::new();
        let mut spans = Vec::new();
        let mut active_link = None;
        let mut link_opened = false;
        parse_runs_with_link(
            &returned,
            &plain,
            &mut active_link,
            &mut link_opened,
            |text, style, opened| {
                value.push_str(text);
                spans.push((value.len(), style.clone(), opened));
            },
        );
        if value.is_empty() {
            continue;
        }
        for (sub_row, glyphs) in split(&value, &spans).into_iter().enumerate() {
            let mut col = x;
            for glyph in glyphs {
                frame.put(
                    frame_clip,
                    col,
                    row_y + sub_row as i32,
                    &glyph.value,
                    &glyph.style,
                );
                col += glyph.width as i32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cell, Hyperlink};

    #[test]
    fn captured_transform_identity_and_mutation() {
        let mut count = 0usize;
        let first = TextTransform::from(move |line: &str, idx: usize| {
            count += 1;
            format!("{count}:{idx}:{line}")
        });
        let cloned = first.clone();
        let second = TextTransform::from(|line: &str, _| line.to_owned());
        assert_eq!(first, cloned);
        assert_ne!(first, second);
        let wrapped = TransformFn::Captured(first);
        assert_eq!(wrapped.apply("a", 0), "1:0:a");
        assert_eq!(TransformFn::Captured(cloned).apply("b", 1), "2:1:b");
    }

    #[test]
    fn wrap_sgr_line_keeps_chalk_order_and_links() {
        let style = TextStyle {
            color: Some("red".into()),
            background: Some("blue".into()),
            bold: true,
            italic: true,
            underline: true,
            ..Default::default()
        };
        assert_eq!(
            wrap_sgr_line("hi", &style),
            "\x1b[4m\x1b[3m\x1b[1m\x1b[44m\x1b[31mhi\x1b[39m\x1b[49m\x1b[22m\x1b[23m\x1b[24m"
        );
        let green = TextStyle {
            color: Some("green".into()),
            ..Default::default()
        };
        assert_eq!(
            wrap_sgr_line("a\x1b[31mb\x1b[39mc", &green),
            "\x1b[32ma\x1b[31mb\x1b[32mc\x1b[39m"
        );
        assert_eq!(
            wrap_sgr_line("\x1b]8;;https://a.test\x07ab", &green),
            "\x1b[32m\x1b]8;;https://a.test\x07ab\x1b[39m"
        );
    }

    #[test]
    fn slice_and_paint_clip_before_callback() {
        let link = Hyperlink::new("https://a.test");
        let style = TextStyle {
            color: Some("red".into()),
            link: Some(link.clone()),
            ..Default::default()
        };
        let row = vec![
            Glyph {
                value: "界".into(),
                style: style.clone(),
                width: 2,
                link_opened: true,
            },
            Glyph {
                value: "a".into(),
                style: style.clone(),
                width: 1,
                link_opened: false,
            },
            Glyph {
                value: "界".into(),
                style: style.clone(),
                width: 2,
                link_opened: false,
            },
        ];
        let sliced = slice_line_to_columns(&row, 1, 4);
        assert_eq!(
            sliced.iter().map(|g| g.value.as_str()).collect::<Vec<_>>(),
            [" ", "a", " "]
        );
        assert!(sliced.iter().all(|g| g.style == style));

        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = seen.clone();
        let cb = TransformFn::Captured(TextTransform::from(move |line: &str, idx: usize| {
            log.borrow_mut().push((idx, line.to_owned()));
            format!("{idx}[{line}]")
        }));
        let mut clip = ExplicitClip::default();
        clip.intersect_x(0, 6);
        clip.intersect_x(1, 4);
        clip.intersect_y(0, 3);
        clip.intersect_y(1, 2);
        let mut frame = Frame {
            rows: vec![vec![Cell::default(); 8]; 3],
            ..Default::default()
        };
        let frame_clip = Clip {
            left: 0,
            top: 0,
            right: 8,
            bottom: 3,
        };
        paint_transformed(
            vec![row.clone(), row],
            &cb,
            0,
            0,
            frame_clip,
            clip,
            &mut frame,
        );
        assert_eq!(
            *seen.borrow(),
            vec![(
                1,
                "\x1b[31m\x1b]8;;https://a.test\x07 a \x1b]8;;\x07\x1b[39m".to_owned()
            )]
        );
        assert_eq!(frame.rows[1][2].symbol, "[");
        assert_eq!(frame.rows[1][4].style.link.as_ref(), Some(&link));
    }
}
