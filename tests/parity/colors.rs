use dioxus_ink::prelude::*;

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

fn swatches() -> Element {
    let mut bright = use_signal(|| false);
    use_input(true, move |_| bright.set(true));
    let (names, fg, bg) = if bright() {
        (
            [
                "blackBright",
                "redBright",
                "greenBright",
                "yellowBright",
                "blueBright",
                "magentaBright",
                "cyanBright",
                "whiteBright",
                "grey",
            ],
            "yellow",
            "cyan",
        )
    } else {
        (
            [
                "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white", "gray",
            ],
            "magentaBright",
            "blueBright",
        )
    };
    rsx! {
        column {
            for (index, name) in names.into_iter().enumerate() {
                text { key: "{index}", color: fg, background_color: bg, "L"
                    text { color: name, "F" }
                    text { background_color: name, "B" }
                    "R"
                }
            }
        }
    }
}

// [spec:dtui:req:ink.text.palette]
pub fn palette() -> std::io::Result<()> {
    let mut view = Renderer::mount(
        VirtualDom::new(swatches),
        std::io::sink(),
        Options {
            columns: 20,
            rows: 24,
            ..Default::default()
        },
    )?;
    let mut rows = view.frame.lines(true);
    view.input(Input::Key(Key::press(KeyCode::Enter)))?;
    rows.extend(view.frame.lines(true));
    view.unmount()?;
    print!("{}", rows.join("\n"));
    Ok(())
}
