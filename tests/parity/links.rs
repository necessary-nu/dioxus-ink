use dioxus_ink::prelude::*;

pub(super) fn run() -> std::io::Result<()> {
    let cases: &[(usize, fn() -> Element)] = &[
        (
            6,
            || rsx! { text { "\x1b]8;;https://a.test\x07hello world\x1b]8;;\x07" } },
        ),
        (
            6,
            || rsx! { text { "\x1b]8;;https://a.test\x1b\\hello world\x1b]8;;\x1b\\" } },
        ),
        (
            4,
            || rsx! { text { "\u{9d}8;id=1;https://c1.test\u{9c}abcdefg\u{9d}8;;\u{9c}" } },
        ),
        (
            6,
            || rsx! { text { wrap: "hard", "\x1b]8;;https://a.test\x07ab界cdef\x1b]8;;\x07" } },
        ),
        (
            4,
            || rsx! { text { wrap: "hard", "\x1b]8;;https://a.test\x07a界b界c\x1b]8;;\x07" } },
        ),
        (
            5,
            || rsx! { text { "a \x1b]8;;https://a.test\x07界界x\x1b]8;;\x07 b" } },
        ),
        (
            4,
            || rsx! { text { wrap: "hard", "\x1b]8;id=a:k=v;https://a.test\x07abcdef\x1b]8;;\x07" } },
        ),
        (
            12,
            || rsx! { text { "\x1b]8;;https://a.test\x07ab\n\ncd\x1b]8;;\x07" } },
        ),
        (
            12,
            || rsx! { text { color: "red", "\x1b]8;;https://a.test\x07ab" newline {} "cd\x1b]8;;\x07" } },
        ),
        (
            4,
            || rsx! { text { "\x1b]8;;https://a.test\x07abcdef\nghijkl\x1b]8;;\x07" } },
        ),
        (
            4,
            || rsx! { text { "\x1b]8;;https://a.test\x1b\\abcdef\ngh\x1b]8;;\x1b\\" } },
        ),
        (
            4,
            || rsx! { text { "\x1b]8;;https://a.test\x1b\\ab\ncdefgh\x1b]8;;\x1b\\" } },
        ),
        (
            12,
            || rsx! { text { color: "red", "x" "\x1b]8;;https://a.test\x07ab\x1b]8;;\x07" "y" } },
        ),
        (
            12,
            || rsx! { text { "\x1b]8;;https://a.test\x07a\x1b[31mb\x1b[39mc\x1b]8;;\x07" } },
        ),
        (
            12,
            || rsx! { text { color: "red", "\x1b]8;;https://a.test\x07a\x1b[34mb\x1b[0mc\x1b]8;;\x07" } },
        ),
        (
            12,
            || rsx! { text { "\x1b]8;;https://a.test\x07ab\x1b]8;;\x07\x1b]8;;https://b.test\x1b\\cd\x1b]8;;\x1b\\" } },
        ),
        (
            12,
            || rsx! { text { "\x1b]8;;https://a.test\x07ab\x1b]8;;https://b.test\x07cd\x1b]8;;\x07" } },
        ),
        (
            12,
            || rsx! { text { "a\x1b]0;title\x07b\u{9d}2;hi\u{9c}c\x1b]8;;https://e.test\x07\x1b]8;;\x07d\x1b]8;nosemi\x07e" } },
        ),
        (12, || rsx! { text { "f\x1b]8;;https://cut.test" } }),
        (12, || rsx! { text { "\x1b]8;;https://open.test\x07tail" } }),
        (
            6,
            || rsx! { row { background_color: "blue", width: 6, text { "\x1b]8;;https://a.test\x07ab\x1b]8;;\x07" } } },
        ),
        (
            5,
            || rsx! { text { wrap: "truncate-end", color: "red", "\x1b]8;;https://a.test\x07abcdefg\x1b]8;;\x07" } },
        ),
        (
            5,
            || rsx! { text { wrap: "truncate-start", color: "red", "\x1b]8;;https://a.test\x07abcdefg\x1b]8;;\x07" } },
        ),
        (
            5,
            || rsx! { text { wrap: "truncate-middle", color: "red", "\x1b]8;;https://a.test\x07abcdefg\x1b]8;;\x07" } },
        ),
        (
            4,
            || rsx! { text { wrap: "truncate-end", "\x1b]8;;https://a.test\x07a界bc\x1b]8;;\x07" } },
        ),
        (
            4,
            || rsx! { text { wrap: "truncate-start", "\x1b]8;;https://a.test\x07ab界c\x1b]8;;\x07" } },
        ),
        (
            5,
            || rsx! { text { wrap: "truncate-middle", "\x1b]8;;https://a.test\x07a界bc界d\x1b]8;;\x07" } },
        ),
        (
            2,
            || rsx! { text { wrap: "truncate-end", "\x1b]8;;https://a.test\x07界abc\x1b]8;;\x07" } },
        ),
        (
            5,
            || rsx! { text { wrap: "truncate-end", color: "red", "\x1b]8;;https://a.test\x07ab\x1b]8;;\x07cdefg" } },
        ),
        (
            6,
            || rsx! { text { wrap: "truncate-middle", "ab\x1b]8;;https://a.test\x07cdefgh\x1b]8;;\x07ij" } },
        ),
        (
            5,
            || rsx! { text { wrap: "truncate-end", "\x1b]8;;https://a.test\x07abcdef\nghijkl\x1b]8;;\x07" } },
        ),
        (
            1,
            || rsx! { text { wrap: "truncate-end", color: "red", "\x1b]8;;https://a.test\x07abcdef\x1b]8;;\x07" } },
        ),
        (
            5,
            || rsx! { text { wrap: "truncate-end", "\u{9d}8;id=2;https://st.test\u{9c}abcdefg\u{9d}8;;\u{9c}" } },
        ),
        (4, || {
            rsx! {
                row { width: 4, overflow: "hidden", content_offset_x: 1,
                    row { width: 6, flex_shrink: 0, text { "\x1b]8;;https://a.test\x07界bc界\x1b]8;;\x07" } }
                }
            }
        }),
        (
            12,
            || rsx! { text { "\x1b]8;;https://a.test\x07a" text { color: "blue", "b\nc" } "d\x1b]8;;\x07" } },
        ),
    ];
    let rendered = cases
        .iter()
        .map(|&(columns, app)| render_to_string(app, columns))
        .collect::<Vec<_>>()
        .join("\0");
    print!("{rendered}");
    Ok(())
}

// [spec:dtui:req:ink.text.links/test]
#[test]
fn osc8_links_survive_wraps_breaks_and_truncation() -> Result<(), String> {
    use dioxus_ink::{Hyperlink, output::Output};

    struct Observation {
        wrapped_rows: Vec<String>,
        wrapped_links: Vec<Vec<Option<Hyperlink>>>,
        truncated_links: Vec<Option<Hyperlink>>,
        clipped_links: Vec<Option<Hyperlink>>,
        incremental_update: String,
    }

    fn capture() -> Observation {
        fn wrapped() -> Element {
            rsx! {
                column {
                    text { color: "red", "\x1b]8;id=1;https://a.test\x07a界\nbc\x1b]8;;\x07d" }
                }
            }
        }
        fn truncated() -> Element {
            rsx! {
                text { wrap: "truncate-middle", color: "red", "\x1b]8;;https://b.test\x07abcdefg\x1b]8;;\x07" }
            }
        }
        fn clipped() -> Element {
            rsx! {
                row { width: 4, overflow: "hidden", content_offset_x: 1,
                    row { width: 6, flex_shrink: 0, text { "\x1b]8;;https://c.test\x07界bc界\x1b]8;;\x07" } }
                }
            }
        }

        let mut tree = TerminalTree::default();
        VirtualDom::new(wrapped).rebuild(&mut tree);
        let wrapped_frame = tree.layout(4, 4);

        let mut trunc_tree = TerminalTree::default();
        VirtualDom::new(truncated).rebuild(&mut trunc_tree);
        let trunc_frame = trunc_tree.layout(5, 2);

        let mut clip_tree = TerminalTree::default();
        VirtualDom::new(clipped).rebuild(&mut clip_tree);
        let clip_frame = clip_tree.layout(4, 2);

        let mut bytes = Vec::new();
        let opts = Options {
            interactive: true,
            incremental: true,
            columns: 10,
            rows: 4,
            screen_reader: false,
            ..Options::default()
        };
        let mut out = Output::new(&mut bytes, opts).unwrap();
        let mut live_tree = TerminalTree::default();
        VirtualDom::new(|| rsx! { text { "\x1b]8;;https://a.test\x07old\x1b]8;;\x07" } })
            .rebuild(&mut live_tree);
        out.draw(&live_tree, None).unwrap();
        let mut next_tree = TerminalTree::default();
        VirtualDom::new(|| rsx! { text { "\x1b]8;;https://a.test\x07old2\x1b]8;;\x07" } })
            .rebuild(&mut next_tree);
        out.draw(&next_tree, None).unwrap();
        drop(out);
        let full = String::from_utf8(bytes).unwrap();
        let incremental_update = full.split_once("old\x1b]8;;\x07").unwrap().1.to_owned();

        Observation {
            wrapped_rows: wrapped_frame.lines(true),
            wrapped_links: wrapped_frame
                .rows
                .into_iter()
                .map(|row| row.into_iter().map(|c| c.style.link).collect())
                .collect(),
            truncated_links: trunc_frame.rows[0]
                .iter()
                .map(|c| c.style.link.clone())
                .collect(),
            clipped_links: clip_frame.rows[0]
                .iter()
                .map(|c| c.style.link.clone())
                .collect(),
            incremental_update,
        }
    }

    fn verify(
        Observation {
            wrapped_rows,
            wrapped_links,
            truncated_links,
            clipped_links,
            incremental_update,
        }: Observation,
    ) -> Result<(), String> {
        let a = Hyperlink::with_params("https://a.test", "id=1");
        let b = Hyperlink::new("https://b.test");
        let c = Hyperlink::new("https://c.test");
        if wrapped_links[0][..3] != [Some(a.clone()), Some(a.clone()), Some(a.clone())]
            || wrapped_links[0][3].is_some()
            || wrapped_links[1] != [Some(a.clone()), Some(a.clone()), None, None]
        {
            return Err(format!("wrong wrapped links {wrapped_links:?}"));
        }
        if wrapped_rows
            != [
                "\x1b[31m\x1b]8;id=1;https://a.test\x07a界\x1b]8;;\x07\x1b[0m",
                "\x1b[31m\x1b]8;id=1;https://a.test\x07bc\x1b]8;;\x07d\x1b[0m",
            ]
        {
            return Err(format!("wrong styled rows {wrapped_rows:?}"));
        }
        if truncated_links
            != [
                Some(b.clone()),
                Some(b.clone()),
                None,
                Some(b.clone()),
                Some(b),
            ]
        {
            return Err(format!("ellipsis inherited link {truncated_links:?}"));
        }
        if clipped_links != [Some(c.clone()), Some(c.clone()), Some(c.clone()), Some(c)] {
            return Err(format!("clipped wide cells dropped link {clipped_links:?}"));
        }
        if !incremental_update.contains("\r\x1b[1A\x1b[K\x1b]8;;https://a.test\x07old2\x1b]8;;\x07")
        {
            return Err(format!(
                "incremental link update did not use full line {incremental_update:?}"
            ));
        }
        Ok(())
    }

    verify(capture())
}
