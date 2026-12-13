use dioxus_tui::prelude::*;

pub(super) fn escapes() -> Element {
    let samples = [
        "\x1b[38:5:202;48:2:0:16:80:144mab界cdefg\x1b[0m!",
        "\u{9b}38:2::9:33:99;48:5:37;4:3mabcdefg\x1b[4:0mhi\x1b[0m!",
        "\x1b[38:2:7:8:9;4:1ma\x1b[4:mb\x1b[4:2mc\x1b[24md",
        "\x1b[31mA\x1b[38:2:4:5:6:7;58:2:3:4:5;1mB\x1b[48:5:212:2mC\x1b[0m!",
        "A\x1b[4;8HB\u{9b}2JC\x1b[KD\u{9b}13DE\x1b[?25lF",
        "G\x1b7H\x1b8I\x1b#8J\x1b[1 qK\u{9b}?25lL",
        "a\x1b[1;?3mb\x1b[1;3 mc\x1b[3",
    ];
    rsx! {
        column {
            for value in samples {
                text { wrap: "hard", "{value}" }
            }
        }
    }
}

// [spec:dtui:req:ink.text.escapes/test]
#[test]
fn embedded_styles_wrap_without_cursor_payload() -> Result<(), String> {
    use dioxus_tui::TextStyle;

    struct Snapshot {
        rows: Vec<String>,
        styles: Vec<Vec<TextStyle>>,
    }

    fn capture(columns: usize) -> Snapshot {
        let mut tree = TerminalTree::default();
        VirtualDom::new(escapes).rebuild(&mut tree);
        let frame = tree.layout(columns, 20);
        Snapshot {
            rows: frame.lines(false),
            styles: frame
                .rows
                .into_iter()
                .map(|row| row.into_iter().map(|cell| cell.style).collect())
                .collect(),
        }
    }

    fn verify(Snapshot { rows, styles }: Snapshot) -> Result<(), String> {
        if rows
            != [
                "ab界cd", "efg!", "abcdef", "ghi!", "abcd", "ABC!", "ABCDEF", "GHIJKL", "abc",
            ]
        {
            return Err(format!("wrong wrap or visible control payload {rows:?}"));
        }
        let indexed = TextStyle {
            color: Some("ansi256(202)".into()),
            background: Some("rgb(16,80,144)".into()),
            ..Default::default()
        };
        let underlined = TextStyle {
            color: Some("rgb(9,33,99)".into()),
            background: Some("ansi256(37)".into()),
            underline: true,
            ..Default::default()
        };
        if styles[0][0] != indexed
            || styles[1][2] != indexed
            || styles[1][3] != TextStyle::default()
        {
            return Err(format!(
                "incorrect wrapped indexed color {:?}",
                &styles[..2]
            ));
        }
        let plain = TextStyle {
            underline: false,
            ..underlined.clone()
        };
        if styles[2][5] != underlined || styles[3][0] != underlined || styles[3][1] != plain {
            return Err(format!(
                "underline changed other attributes {:?}",
                &styles[2..4]
            ));
        }
        let red = TextStyle {
            color: Some("red".into()),
            bold: true,
            ..Default::default()
        };
        if styles[5][1] != red || styles[5][2] != red {
            return Err(format!(
                "invalid color groups changed styles {:?}",
                styles[5]
            ));
        }
        if styles[6..]
            .iter()
            .flatten()
            .any(|s| *s != TextStyle::default())
        {
            return Err(format!(
                "non-SGR or malformed CSI changed styles {:?}",
                &styles[6..]
            ));
        }
        Ok(())
    }

    verify(capture(6))
}
