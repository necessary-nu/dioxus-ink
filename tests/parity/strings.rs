use dioxus_tui::{LineTransform, prelude::*};
use dioxus_vdom::AttributeValue;
use std::io::{self, Write};

fn components() -> Element {
    fn number(s: &str, n: usize) -> String {
        format!("{n}-{s}")
    }
    rsx! {
        column {
            row { text { "a" text { "b" } } spacer {} text { "end" } }
            transform { transform_line: AttributeValue::any_value(number as LineTransform),
                "line" newline { count: 2 } "end"
            }
        }
    }
}

fn flex() -> Element {
    rsx! {
        row { padding_x: 1, gap: 1, height: 3, align_items: "center",
            row { width: "50%", justify_content: "center", text { "a" } }
            row { margin_left: 1, flex_grow: 1, justify_content: "flex-end", text { "b" } }
        }
    }
}

fn position() -> Element {
    rsx! {
        row { flex_direction: "row-reverse", flex_wrap: "wrap", gap: 1,
            for name in ["one","two","three"] {
                row { key: "{name}", width: 7, text { "{name}" } }
            }
            text { display: "none", "hidden" }
            row { position: "absolute", left: 0, top: 1, text { "+" } }
        }
    }
}

fn scroll() -> Element {
    rsx! {
        row { width: 6, height: 1, overflow: "hidden", content_offset_x: 2, content_offset_y: 1,
            column { flex_shrink: 0, width: 8, text { "top\nA界bcdef" } }
        }
    }
}

fn wrap() -> Element {
    rsx! {
        column {
            text { "界 e" text { "\u{301}" } " test" }
            text { wrap: "hard", "a bcdefgh\nsecond" }
        }
    }
}

fn truncate() -> Element {
    rsx! {
        column {
            for mode in ["truncate-start","truncate-middle","truncate-end","truncate"] {
                text { key: "{mode}", wrap: mode, "abcdefgh\n1234567" }
            }
        }
    }
}

fn borders() -> Element {
    rsx! {
        column {
            for style in ["single","round","double","bold","singleDouble","doubleSingle","classic","arrow"] {
                row { key: "{style}", border_style: style, border_color: "red", border_bottom: false, text { "x" } }
            }
        }
    }
}

fn spans() -> Element {
    rsx! {
        text { color: "red", bold: true, "R"
            text { color: "blue", underline: true, background_color: "yellow", "B" }
            text { italic: true, strikethrough: true, dim_color: true, inverse: true, "I" }
        }
    }
}

pub fn run(name: &str) -> io::Result<()> {
    let (app, cols): (fn() -> Element, usize) = match name {
        "components" => (components, 16),
        "flex" => (flex, 16),
        "position" => (position, 16),
        "scroll" => (scroll, 8),
        "escapes" => (super::escapes::escapes, 6),
        "wrap" => (wrap, 6),
        "truncate" => (truncate, 6),
        "depth" => (super::colors::depth, 12),
        "borders" => (borders, 6),
        "spans" => (spans, 6),
        _ => return Err(io::Error::other(format!("unknown scene {name}"))),
    };
    if matches!(name, "borders" | "spans") {
        let mut tree = TerminalTree::default();
        VirtualDom::new(app).rebuild(&mut tree);
        print!("{}", tree.layout(cols, 100).lines(true).join("\n"));
    } else {
        print!("{}", render_to_string(app, cols));
    }
    io::stdout().flush()
}
