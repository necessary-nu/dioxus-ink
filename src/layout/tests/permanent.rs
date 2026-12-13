use super::*;

#[test]
fn string_styles_cover_static_and_live_rows() {
    fn app() -> Element {
        rsx! {
            permanent { text { color: "red", "red" } }
            row { background_color: "blue", text { "a" } }
        }
    }
    assert_eq!(render_string(app, 8, Depth::Plain).unwrap(), "red\na");
    assert_eq!(
        render_string(app, 8, Depth::TrueColor).unwrap(),
        "\x1b[31mred\x1b[39m\n\x1b[44ma       \x1b[49m"
    );
}

#[test]
fn permanent_padding_uses_only_an_explicit_background() {
    fn inherited() -> Element {
        rsx! {
            column { background_color: "red",
                column { width: 4, background_color: "blue",
                    permanent { width: 4, padding_left: 1, text { "x" } }
                }
            }
        }
    }
    fn explicit() -> Element {
        rsx! {
            column { background_color: "red",
                permanent { width: 4, padding_left: 1, background_color: "green", text { "x" } }
            }
        }
    }
    assert_eq!(
        render_string(inherited, 8, Depth::TrueColor).unwrap(),
        " \x1b[44mx\x1b[49m"
    );
    assert_eq!(
        render_string(explicit, 8, Depth::TrueColor).unwrap(),
        "\x1b[42m x  \x1b[49m"
    );
}
