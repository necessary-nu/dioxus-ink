use dioxus_tui::prelude::*;

pub fn depth() -> Element {
    rsx! {
        column {
            text { color: "#f60", "A"
                text { color: "rgb( 70, 120 , 255 )", "B" } "C"
                text { color: "ansi256( 222 )", "D" } "E"
                text { color: "bogus", "F" }
                text { color: "", "G" }
                text { color: "#oops", "H" }
            }
            text {
                text { color: "#050505", "K" }
                text { color: "#808080", "L" }
                text { color: "#FAFAFA", "M" }
                text { color: "ansi256(9)", "N" }
                text { color: "ansi256(  3 )", "O" }
            }
            row { width: 10, background_color: "#aBd", text { color: "#123456", "abc" } }
            row { width: 10, background_color: "invalid", text { color: "rgb(1,2)", "xyz" } }
            row { width: 10, background_color: "ansi256( 29 )", text { color: "rgb(255, 0, 153)", "rgb" } }
            row { width: 10, background_color: "rgb(10, 255, 240)", text { color: false, "bg" } }
            row { width: 10, background_color: "", text { "plain" } }
        }
    }
}
