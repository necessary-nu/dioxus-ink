use dioxus_ink::prelude::*;
use std::{
    cell::RefCell,
    io::{self, Write},
    rc::Rc,
};

type CallLog = Rc<RefCell<Vec<(String, usize, String)>>>;

fn encode_case(calls: &CallLog, output: &str) -> String {
    let entries = calls
        .borrow()
        .iter()
        .map(|(tag, index, input)| format!("{tag}\x1f{index}\x1f{input}"))
        .collect::<Vec<_>>()
        .join("\x1e");
    format!("{entries}\x1d{output}")
}

type Builder = Box<dyn FnOnce(CallLog) -> Element>;

thread_local! {
    static PENDING: RefCell<Option<(Builder, CallLog)>> = RefCell::new(None);
}

fn run_string(columns: usize, build: impl FnOnce(CallLog) -> Element + 'static) -> String {
    fn mount() -> Element {
        let (build, calls) = PENDING.with_borrow_mut(Option::take).unwrap();
        build(calls)
    }
    let calls: CallLog = Rc::new(RefCell::new(Vec::new()));
    PENDING.with_borrow_mut(|slot| *slot = Some((Box::new(build), calls.clone())));
    let output = render_to_string(mount, columns);
    encode_case(&calls, &output)
}

fn capture_all() -> io::Result<Vec<String>> {
    let mut results = Vec::new();
    let rec = |calls: &CallLog, tag: &'static str, mut f: Box<dyn FnMut(&str, usize) -> String>| {
        let calls = calls.clone();
        move |line: &str, index: usize| {
            calls
                .borrow_mut()
                .push((tag.to_owned(), index, line.to_owned()));
            f(line, index)
        }
    };

    let prefix = ">>".to_owned();
    results.push(run_string(4, move |calls| {
        let p = prefix.clone();
        let t = rec(&calls, "out", Box::new(move |s, i| format!("{p}{i}:{s}")));
        rsx! { transform { transform_line: t, "abcdef" } }
    }));

    let tag_prefix = "#".to_owned();
    results.push(run_string(6, move |calls| {
        let p = tag_prefix.clone();
        let t = rec(
            &calls,
            "out",
            Box::new(move |s, i| format!("\x1b[1m{p}{i}:{s}\x1b[22m")),
        );
        rsx! {
            transform { transform_line: t, "\x1b]8;id=1;https://a.test\x07hello world\x1b]8;;\x07" }
        }
    }));

    let base_url = "https://row.test/".to_owned();
    results.push(run_string(6, move |calls| {
        let url = base_url.clone();
        let t = rec(
            &calls,
            "out",
            Box::new(move |s, i| format!("\x1b]8;id={i};{url}{i}\x07{s}\x1b]8;;\x07")),
        );
        rsx! {
            transform { transform_line: t,
                text { color: "red", underline: true, "hello world" }
            }
        }
    }));

    let st_url = "https://st.test/".to_owned();
    results.push(run_string(10, move |calls| {
        let url = st_url.clone();
        let t = rec(
            &calls,
            "out",
            Box::new(move |s, i| format!("\x1b]8;id={i};{url}{i}\x1b\\{s}\x1b]8;;\x1b\\")),
        );
        rsx! { transform { transform_line: t, "ab\ncd" } }
    }));

    results.push(run_string(10, move |calls| {
        let t = rec(&calls, "out", Box::new(|s, i| format!("{i}:{s}")));
        rsx! {
            column { overflow: "hidden", height: 2, content_offset_y: 1,
                column { height: 4, flex_shrink: 0,
                    transform { transform_line: t, "a\nb\nc\nd" }
                }
            }
        }
    }));

    results.push(run_string(6, move |calls| {
        let t = rec(&calls, "out", Box::new(|s, i| format!("{i}:{s}")));
        rsx! {
            column { width: 6, height: 3, border_style: "single", overflow: "hidden", content_offset_x: 1, content_offset_y: 1,
                column { width: 8, height: 4, flex_shrink: 0,
                    transform { transform_line: t, "012345\nabcdef\nABCDEF\n987654" }
                }
            }
        }
    }));

    results.push(run_string(4, move |calls| {
        let t = rec(&calls, "out", Box::new(|s, i| format!("[{i}:{s}]")));
        rsx! {
            row { width: 4, overflow: "hidden", content_offset_x: 1,
                row { width: 6, flex_shrink: 0,
                    transform { transform_line: t, "\x1b]8;;https://a.test\x07界bc界\x1b]8;;\x07" }
                }
            }
        }
    }));

    results.push(run_string(4, move |calls| {
        let t1 = rec(&calls, "off", Box::new(|s, i| format!("{i}:{s}")));
        let t2 = rec(&calls, "zero", Box::new(|s, i| format!("{i}:{s}")));
        let t3 = rec(&calls, "none", Box::new(|s, i| format!("{i}:{s}")));
        let t4 = rec(&calls, "empty", Box::new(|s, i| format!("{i}:{s}")));
        rsx! {
            column {
                column { overflow: "hidden", height: 1, content_offset_y: 5,
                    column { height: 3, flex_shrink: 0, transform { transform_line: t1, "a\nb\nc" } }
                }
                row { overflow: "hidden", width: 0, height: 1,
                    row { width: 6, flex_shrink: 0, transform { transform_line: t2, "abcdef" } }
                }
                column { display: "none", transform { transform_line: t3, "hidden" } }
                transform { transform_line: t4, "" }
            }
        }
    }));

    results.push(run_string(3, move |calls| {
        let t1 = rec(
            &calls,
            "clip",
            Box::new(|s, i| format!("{i}:{}", if s.is_empty() { "EMPTY" } else { s })),
        );
        let t2 = rec(&calls, "blank", Box::new(|s, i| format!("{i}[{s}]")));
        rsx! {
            column {
                column { width: 3, overflow: "hidden", content_offset_x: 3,
                    column { width: 6, flex_shrink: 0, transform { transform_line: t1, "abcdef\nxy" } }
                }
                transform { transform_line: t2, "a\n\nc" }
            }
        }
    }));

    let tag = "N".to_owned();
    results.push(run_string(6, move |calls| {
        let tag1 = tag.clone();
        let tag2 = tag.clone();
        let t1 = rec(
            &calls,
            "wrap",
            Box::new(move |s, i| format!("{tag1}{i}{}", s.to_uppercase())),
        );
        let t2 = rec(
            &calls,
            "trunc",
            Box::new(move |s, i| format!("{tag2}{i}:{}", s.to_uppercase())),
        );
        rsx! {
            column {
                column { width: 3,
                    text { wrap: "hard", color: "green",
                        "a"
                        transform { transform_line: t1, "cat" newline {} "dog" }
                        "z"
                    }
                }
                text { wrap: "truncate-end", color: "red",
                    transform { transform_line: t2, "abcdefg\nhijklm" }
                }
            }
        }
    }));

    let nested_url = "https://n.test/".to_owned();
    results.push(run_string(6, move |calls| {
        let url = nested_url.clone();
        let t = rec(
            &calls,
            "in",
            Box::new(move |s, i| format!("\x1b]8;;{url}{i}\x07\x1b[1m{s}\x1b[22m\x1b]8;;\x07")),
        );
        rsx! {
            text { color: "red",
                transform { transform_line: t, "hello world" }
            }
        }
    }));

    results.push(run_string(5, move |calls| {
        let tin = rec(&calls, "in", Box::new(|s, i| format!("{i}:{s}")));
        let tout = rec(&calls, "out", Box::new(|s, i| format!("{i}:{s}")));
        rsx! {
            column { overflow: "hidden", height: 1, content_offset_y: 5,
                column { height: 3, flex_shrink: 0,
                    text { transform { transform_line: tin, "a\nb\nc" } }
                    transform { transform_line: tout, "x\ny\nz" }
                }
            }
        }
    }));

    results.push(run_string(6, move |calls| {
        let tin = rec(
            &calls,
            "in",
            Box::new(|s, i| format!("\x1b[1m{i}>{s}\x1b[22m")),
        );
        let tout = rec(
            &calls,
            "out",
            Box::new(|s, i| format!("\x1b]8;;https://row.test/{i}\x07{i}:{s}\x1b]8;;\x07")),
        );
        rsx! {
            transform { transform_line: tout,
                text { color: "green",
                    "x"
                    transform { transform_line: tin,
                        text { color: "red", "ab\ncdef" }
                    }
                    "y"
                }
            }
        }
    }));

    results.push(run_string(10, move |calls| {
        let t1 = rec(&calls, "direct", Box::new(|s, i| format!("{i}:{s}")));
        let t2 = rec(&calls, "child-text", Box::new(|s, i| format!("{i}:{s}")));
        let t3 = rec(&calls, "nested", Box::new(|s, i| format!("{i}:{s}")));
        rsx! {
            column {
                row { background_color: "blue",
                    transform { transform_line: t1, "hi" }
                }
                row { background_color: "blue",
                    transform { transform_line: t2, text { "hi" } }
                }
                row { background_color: "blue",
                    text { background_color: "yellow",
                        transform { transform_line: t3, text { color: "red", "hi" } }
                    }
                }
            }
        }
    }));

    results.push(run_string(12, move |calls| {
        let t1 = rec(
            &calls,
            "rst",
            Box::new(|_, _| "\x1b[34mX\x1b[39mY\x1b[0mZ".into()),
        );
        let t2 = rec(&calls, "sgr", Box::new(|_, _| "\x1b[31mred".into()));
        let t3 = rec(
            &calls,
            "lnk",
            Box::new(|_, _| "\x1b]8;;https://a.test\x07link".into()),
        );
        rsx! {
            column {
                text { color: "green", bold: true, transform { transform_line: t1, "a" } }
                text { color: "green", transform { transform_line: t2, "a" } "after" }
                text { transform { transform_line: t3, "a" } "after" }
            }
        }
    }));

    {
        let calls: CallLog = Rc::new(RefCell::new(Vec::new()));
        let live_calls = calls.clone();
        let mut out = Vec::new();
        let mut renderer = Renderer::mount(
            VirtualDom::new_with_props(
                |calls: CallLog| {
                    let mut step = use_signal(|| 0usize);
                    use_input(true, move |_| step += 1);
                    let cur = step();
                    let label = ["A", "BB", "CCC"][cur];
                    let c_in = calls.clone();
                    let c_out = calls.clone();
                    let tin = move |s: &str, i: usize| {
                        c_in.borrow_mut().push(("in".into(), i, s.to_owned()));
                        format!("{label}:{s}")
                    };
                    let tout = move |s: &str, i: usize| {
                        c_out.borrow_mut().push(("out".into(), i, s.to_owned()));
                        format!("\x1b]8;;https://step.test/{cur}/{i}\x07{label}>{s}\x1b]8;;\x07")
                    };
                    rsx! {
                        column {
                            text { color: "green", transform { transform_line: tin, "x" } }
                            transform { transform_line: tout, "y" }
                        }
                    }
                },
                live_calls,
            ),
            &mut out,
            Options {
                columns: 16,
                interactive: false,
                debug: true,
                screen_reader: false,
                ..Default::default()
            },
        )?;
        let mut stages = Vec::new();
        for step in 0..3 {
            if step > 0 {
                renderer.input(Input::Key(Key::press(KeyCode::Enter)))?;
            }
            let rendered = renderer.frame.lines(true).join("\n");
            let taken = Rc::new(RefCell::new(std::mem::take(&mut *calls.borrow_mut())));
            stages.push(encode_case(&taken, &rendered));
        }
        renderer.unmount()?;
        results.push(stages.join("\x1c"));
    }

    Ok(results)
}

pub(super) fn run() -> io::Result<()> {
    io::stdout().write_all(capture_all()?.join("\0").as_bytes())
}

// [spec:dtui:req:ink.text.transforms/test]
#[test]
fn captured_transforms_preserve_styles_links_and_clip_order() -> Result<(), String> {
    #[derive(Clone, Copy)]
    enum Scenario {
        OuterWrap,
        ClipY,
        WideLink,
        Skipped,
        ClippedNested,
        NestedInOuter,
        Live,
    }

    struct Outcome {
        scenario: Scenario,
        calls: Vec<(String, usize, String)>,
        output: String,
    }

    fn decode(encoded: &str) -> (Vec<(String, usize, String)>, String) {
        let (raw_calls, output) = encoded.split_once('\x1d').unwrap();
        let calls = if raw_calls.is_empty() {
            Vec::new()
        } else {
            raw_calls
                .split('\x1e')
                .map(|entry| {
                    let mut parts = entry.splitn(3, '\x1f');
                    let tag = parts.next().unwrap().to_owned();
                    let index = parts.next().unwrap().parse::<usize>().unwrap();
                    let input = parts.next().unwrap().to_owned();
                    (tag, index, input)
                })
                .collect()
        };
        (calls, output.to_owned())
    }

    fn observe(scenario: Scenario) -> Outcome {
        let results = capture_all().unwrap();
        let idx = match scenario {
            Scenario::OuterWrap => 0,
            Scenario::ClipY => 4,
            Scenario::WideLink => 6,
            Scenario::Skipped => 7,
            Scenario::ClippedNested => 11,
            Scenario::NestedInOuter => 12,
            Scenario::Live => 15,
        };
        if matches!(scenario, Scenario::Live) {
            let stages: Vec<_> = results[idx].split('\x1c').map(decode).collect();
            let calls = stages.iter().flat_map(|(c, _)| c.iter().cloned()).collect();
            let output = stages
                .into_iter()
                .map(|(_, o)| o)
                .collect::<Vec<_>>()
                .join("\x1c");
            return Outcome {
                scenario,
                calls,
                output,
            };
        }
        let (calls, output) = decode(&results[idx]);
        Outcome {
            scenario,
            calls,
            output,
        }
    }

    fn verify(
        Outcome {
            scenario,
            calls,
            output,
        }: Outcome,
    ) -> Result<(), String> {
        let ok = match scenario {
            Scenario::OuterWrap => {
                calls
                    == [
                        ("out".into(), 0, "abcd".into()),
                        ("out".into(), 1, "ef".into()),
                    ]
                    && output == ">>0:abcd\n>>1:ef"
            }
            Scenario::ClipY => {
                calls == [("out".into(), 1, "b".into()), ("out".into(), 2, "c".into())]
                    && output == "1:b\n2:c"
            }
            Scenario::WideLink => {
                calls
                    == [(
                        "out".into(),
                        0,
                        "\x1b]8;;https://a.test\x07 bc \x1b]8;;\x07".into(),
                    )]
                    && output == "[0:\x1b]8;;https://a.test\x07 bc \x1b]8;;\x07]"
            }
            Scenario::Skipped => calls.is_empty() && output == "\n",
            Scenario::ClippedNested => {
                calls.len() == 6 && calls.iter().all(|(tag, _, _)| tag == "in")
            }
            Scenario::NestedInOuter => {
                calls.len() == 7
                    && output.contains("\x1b]8;;https://row.test/0\x07")
                    && output.contains("\x1b]8;;https://row.test/2\x07")
            }
            Scenario::Live => {
                let stages: Vec<&str> = output.split('\x1c').collect();
                calls.len() == 9
                    && stages.len() == 3
                    && stages[0].contains("A>y")
                    && stages[1].contains("BB>y")
                    && stages[2].contains("CCC>y")
                    && stages[2].contains("https://step.test/2/0")
            }
        };
        if !ok {
            return Err(format!("scenario failed: {calls:?} {output:?}"));
        }
        Ok(())
    }

    for scenario in [
        Scenario::OuterWrap,
        Scenario::ClipY,
        Scenario::WideLink,
        Scenario::Skipped,
        Scenario::ClippedNested,
        Scenario::NestedInOuter,
        Scenario::Live,
    ] {
        verify(observe(scenario))?;
    }
    Ok(())
}
