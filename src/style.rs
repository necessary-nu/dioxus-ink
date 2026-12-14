use crate::{access::Accessible, text::IntoLineTransform, tree::Node};
use dioxus_core::dioxus_vdom::{AttributeValue, IntoAttributeValue, view::*};
use taffy::prelude::*;

macro_rules! accessible_attribute {
    ($name:ident) => {
        pub fn $name<V, M>(self, value: V) -> Accessible<V::Output>
        where
            V: IntoAttributeBuilderValue<B, $name, M>,
        {
            Accessible(value.append_to(self.0), ())
        }
    };
}

macro_rules! attributes {
    ([$($reader:ident),+] $($name:ident),* $(,)?) => {
        $(
            #[allow(non_camel_case_types)]
            pub enum $reader {}
            impl AttributeDescriptor for $reader {
                const NAME: &'static str = stringify!($reader);
            }
        )+
        impl<B: AttributeBuilderTarget> Accessible<B> {
            $(accessible_attribute!($name);)*
            $(accessible_attribute!($reader);)+

            pub fn transform_line<V, M, A>(
                self,
                value: V,
            ) -> Accessible<
                <AttributeValue as IntoAttributeBuilderValue<B, transform_line, A>>::Output,
            >
            where
                V: IntoLineTransform<M>,
                AttributeValue: IntoAttributeBuilderValue<B, transform_line, A>,
            {
                Accessible(value.into_transform_attribute().append_to(self.0), ())
            }
        }

        #[allow(non_camel_case_types)]
        pub enum transform_line {}
        impl AttributeDescriptor for transform_line {
            const NAME: &'static str = "transform_line";
        }

        $(
            #[allow(non_camel_case_types)]
            pub enum $name {}
            impl AttributeDescriptor for $name {
                const NAME: &'static str = stringify!($name);
            }
        )*
        pub trait TerminalAttributes: AttributeBuilderTarget {
            $(
                fn $reader<V, M>(self, value: V) -> Accessible<V::Output>
                where V: IntoAttributeBuilderValue<Self, $reader, M> {
                    Accessible(value.append_to(self), ())
                }
            )+
            $(
                fn $name<V, M>(self, value: V) -> V::Output
                where V: IntoAttributeBuilderValue<Self, $name, M> {
                    value.append_to(self)
                }
            )*

            fn transform_line<V, M, A>(
                self,
                value: V,
            ) -> <AttributeValue as IntoAttributeBuilderValue<Self, transform_line, A>>::Output
            where
                V: IntoLineTransform<M>,
                AttributeValue: IntoAttributeBuilderValue<Self, transform_line, A>,
            {
                value.into_transform_attribute().append_to(self)
            }
        }
        impl<T, A, C> TerminalAttributes for ElementBuilder<T, A, C> {}
    }
}

attributes! {
    [aria_hidden, aria_label]
    id, box_ref, graphic, width, height, min_width, min_height, max_width, max_height, aspect_ratio,
    flex_direction, flex_wrap, flex_grow, flex_shrink, flex_basis,
    justify_content, align_content, align_items, align_self, gap, row_gap, column_gap,
    padding, padding_x, padding_y, padding_top, padding_right, padding_bottom, padding_left,
    margin, margin_x, margin_y, margin_top, margin_right, margin_bottom, margin_left,
    position, top, left, bottom, right, display, overflow, overflow_x, overflow_y,
    content_offset_x, content_offset_y, border_style, border_top, border_bottom, border_left,
    border_right, border_color, border_background_color, border_dim_color,
    border_top_color, border_bottom_color, border_left_color, border_right_color,
    border_top_dim_color, border_bottom_dim_color, border_left_dim_color, border_right_dim_color,
    border_top_background_color, border_bottom_background_color,
    border_left_background_color, border_right_background_color,
    color, background_color, bold, dim_color, italic, underline, strikethrough, inverse,
    wrap, text_wrap, count, aria_role, aria_state,
}

/// Ink reserves one cell per visible side, regardless of the length of its pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BorderStyle<S = String> {
    pub top_left: S,
    pub top: S,
    pub top_right: S,
    pub right: S,
    pub bottom_right: S,
    pub bottom: S,
    pub bottom_left: S,
    pub left: S,
}

impl<S: Into<String>> IntoAttributeValue for BorderStyle<S> {
    fn into_value(self) -> AttributeValue {
        AttributeValue::any_value(
            [
                self.top_left,
                self.top,
                self.top_right,
                self.right,
                self.bottom_right,
                self.bottom,
                self.bottom_left,
                self.left,
            ]
            .map(Into::into),
        )
    }
}

impl Node {
    pub(crate) fn border_parts(&self) -> Option<[&str; 8]> {
        if let AttributeValue::Any(parts) = self.attr("border_style")? {
            let parts = parts.as_ref().as_any().downcast_ref::<[String; 8]>()?;
            return Some(parts.each_ref().map(String::as_str));
        }
        let mut chars = match self.string("border_style")? {
            "" => return None,
            "round" => "╭─╮│╯─╰│",
            "double" => "╔═╗║╝═╚║",
            "bold" => "┏━┓┃┛━┗┃",
            "singleDouble" => "╓─╖║╜─╙║",
            "doubleSingle" => "╒═╕│╛═╘│",
            "classic" => "+-+|+-+|",
            "arrow" => "↘↓↙←↖↑↗→",
            custom if custom.chars().count() == 8 && !custom.contains(char::is_control) => custom,
            _ => "┌─┐│┘─└│",
        };
        Some(std::array::from_fn(|_| {
            let (part, rest) = chars.split_at(chars.chars().next().unwrap().len_utf8());
            chars = rest;
            part
        }))
    }

    pub(crate) fn string(&self, name: &str) -> Option<&str> {
        match self.attr(name)? {
            AttributeValue::Text(s) => Some(s),
            _ => None,
        }
    }

    pub(crate) fn number(&self, name: &str) -> Option<f32> {
        let n = match self.attr(name)? {
            AttributeValue::Int(value) => *value as f32,
            AttributeValue::Float(value) => *value as f32,
            AttributeValue::Text(value) => value.parse().ok()?,
            _ => return None,
        };
        n.is_finite().then_some(n)
    }

    pub(crate) fn flag(&self, name: &str, fallback: bool) -> bool {
        match self.attr(name) {
            Some(AttributeValue::Bool(b)) => *b,
            Some(AttributeValue::Text(s)) => s == "true",
            _ => fallback,
        }
    }

    fn dimension<T: FromLength + FromPercent>(&self, name: &str, default: T) -> T {
        if let Some(value) = self
            .string(name)
            .and_then(|s| s.strip_suffix('%'))
            .and_then(|s| s.parse::<f32>().ok())
            .filter(|v| v.is_finite())
        {
            return percent(value / 100.);
        }
        self.number(name).map_or(default, length)
    }

    fn edges<T: FromLength>(&self, name: &str) -> Rect<T> {
        let edge = |side, axis| {
            length(
                self.number(&format!("{name}_{side}"))
                    .or_else(|| self.number(&format!("{name}_{axis}")))
                    .or_else(|| self.number(name))
                    .unwrap_or_default(),
            )
        };
        Rect {
            left: edge("left", "x"),
            right: edge("right", "x"),
            top: edge("top", "y"),
            bottom: edge("bottom", "y"),
        }
    }

    fn border_edges(&self) -> Rect<LengthPercentage> {
        let bordered = self.border_parts().is_some();
        let edge = |side| {
            length(if bordered && self.flag(side, true) {
                1.
            } else {
                0.
            })
        };
        Rect {
            left: edge("border_left"),
            right: edge("border_right"),
            top: edge("border_top"),
            bottom: edge("border_bottom"),
        }
    }

    pub(crate) fn direction(&self) -> &str {
        self.string("flex_direction").unwrap_or(
            if matches!(self.tag(), Some("column" | "permanent")) {
                "column"
            } else {
                "row"
            },
        )
    }

    pub(crate) fn style(&self) -> Style {
        let mut style = Style {
            min_size: Size {
                width: self.dimension("min_width", zero()),
                height: self.dimension("min_height", zero()),
            },
            size: Size {
                width: self.dimension("width", auto()),
                height: self.dimension("height", auto()),
            },
            max_size: Size {
                width: self.dimension("max_width", auto()),
                height: self.dimension("max_height", auto()),
            },
            aspect_ratio: self.number("aspect_ratio"),
            padding: self.edges("padding"),
            margin: self.edges("margin"),
            border: self.border_edges(),
            ..Default::default()
        };
        self.apply_flex(&mut style);
        // Yoga boxes establish the containing block for absolute children by default.
        style.position = match self.string("position") {
            Some("static") => Position::Static,
            Some("absolute") => Position::Absolute,
            None if self.tag() == Some("permanent") => Position::Absolute,
            _ => Position::Relative,
        };
        if style.position != Position::Static {
            style.inset = Rect {
                left: self.dimension("left", auto()),
                right: self.dimension("right", auto()),
                top: self.dimension("top", auto()),
                bottom: self.dimension("bottom", auto()),
            };
        }
        style
    }

    fn apply_flex(&self, style: &mut Style) {
        let gap = self.number("gap").unwrap_or_default();
        style.gap = Size {
            width: length(self.number("column_gap").unwrap_or(gap)),
            height: length(self.number("row_gap").unwrap_or(gap)),
        };
        style.flex_direction = match self.direction() {
            "row-reverse" => FlexDirection::RowReverse,
            "column" => FlexDirection::Column,
            "column-reverse" => FlexDirection::ColumnReverse,
            _ => FlexDirection::Row,
        };
        style.flex_wrap = match self.string("flex_wrap") {
            Some("wrap") => FlexWrap::Wrap,
            Some("wrap-reverse") => FlexWrap::WrapReverse,
            _ => FlexWrap::NoWrap,
        };
        style.flex_grow = self
            .number("flex_grow")
            .unwrap_or(if self.tag() == Some("spacer") { 1. } else { 0. });
        style.flex_shrink = self.number("flex_shrink").unwrap_or(1.);
        style.flex_basis = self.dimension("flex_basis", auto());
        style.justify_content = content(self.string("justify_content"));
        style.align_content = content(self.string("align_content"));
        style.align_items = align(self.string("align_items")).unwrap_or(AlignItems::STRETCH);
        style.align_self = align(self.string("align_self"));
    }
}

fn align(value: Option<&str>) -> Option<AlignItems> {
    Some(match value? {
        "flex-start" => AlignItems::FLEX_START,
        "flex-end" => AlignItems::FLEX_END,
        "center" => AlignItems::CENTER,
        "baseline" => AlignItems::BASELINE,
        "stretch" => AlignItems::STRETCH,
        _ => return None,
    })
}

fn content(value: Option<&str>) -> AlignContent {
    match value {
        Some("center") => AlignContent::CENTER,
        Some("flex-end") => AlignContent::FLEX_END,
        Some("space-between") => AlignContent::SPACE_BETWEEN,
        Some("space-around") => AlignContent::SPACE_AROUND,
        Some("space-evenly") => AlignContent::SPACE_EVENLY,
        Some("stretch") => AlignContent::STRETCH,
        _ => AlignContent::FLEX_START,
    }
}
