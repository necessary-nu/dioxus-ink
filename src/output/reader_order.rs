use super::clean;
use crate::tree::{Kind, NodeId, TerminalTree};

impl TerminalTree {
    fn describe_children(
        &self,
        ids: &[NodeId],
        direction: &str,
        inline: bool,
        parent_role: Option<&str>,
    ) -> String {
        let mut children: Vec<_> = ids
            .iter()
            .map(|&id| self.describe(id, parent_role))
            .filter(|s| !s.is_empty())
            .collect();
        if !inline && matches!(direction, "row-reverse" | "column-reverse") {
            children.reverse();
        }
        let sep = if inline {
            ""
        } else if matches!(direction, "row" | "row-reverse") {
            " "
        } else {
            "\n"
        };
        children.join(sep)
    }

    // [spec:dtui:req:ink.access.order]
    pub(crate) fn describe(&self, id: NodeId, parent_role: Option<&str>) -> String {
        let node = &self[id];
        if node.flag("aria_hidden", false)
            || node.string("display") == Some("none")
            || node.tag() == Some("permanent")
        {
            return String::new();
        }
        if let Kind::Text(s) = &node.kind {
            return clean(s);
        }
        if node.tag() == Some("newline") {
            return "\n".repeat(node.number("count").unwrap_or(1.) as usize);
        }
        let role = node.string("aria_role");
        let mut label = if let Some(s) = node.reader_label() {
            clean(s)
        } else {
            self.describe_children(
                &node.children,
                node.direction(),
                matches!(node.tag(), Some("text" | "transform")),
                role,
            )
        };
        if let Some(state) = node.string("aria_state").filter(|s| !s.is_empty()) {
            label = format!("({}) {label}", clean(state));
        }
        if let Some(role) = role.filter(|&r| Some(r) != parent_role) {
            label = format!("{}: {label}", clean(role));
        }
        label
    }

    pub(super) fn spoken(&self, ids: &[NodeId]) -> Vec<String> {
        split_spoken(self.describe_children(ids, "column", false, None))
    }

    pub(super) fn spoken_group(&self, group: NodeId, ids: &[NodeId]) -> Vec<String> {
        split_spoken(self.describe_children(ids, self[group].direction(), false, None))
    }
}

fn split_spoken(text: String) -> Vec<String> {
    if text.is_empty() {
        Vec::new()
    } else {
        text.split('\n').map(str::to_owned).collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;
    use std::{
        cell::RefCell,
        io::{self, Write},
        rc::Rc,
    };

    #[derive(Clone, Default)]
    struct Tape(Rc<RefCell<Vec<u8>>>);

    impl Write for Tape {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.0.borrow_mut().extend_from_slice(data);
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    // [spec:dtui:req:ink.access.order/test]
    #[test]
    fn reader_order_and_static_follow_direction_and_visibility() -> Result<(), String> {
        struct Run {
            direction: &'static str,
            aria_hidden: bool,
            first: String,
            toggled: Vec<String>,
        }

        fn capture(direction: &'static str, aria_hidden: bool) -> Run {
            fn static_view(direction: &'static str) -> Element {
                rsx! {
                    permanent { flex_direction: direction,
                        text { key: "0", "one" }
                        text { key: "1", "two" }
                    }
                    row {
                        text { "a" }
                        spacer {}
                        row { display: "none", text { "skip" } }
                        text { "b" }
                    }
                    row { flex_direction: "row-reverse",
                        text { "r1" }
                        column { flex_direction: "column-reverse",
                            text { "c1" }
                            text { "c2" }
                        }
                        text { "r2" }
                    }
                }
            }
            const ITEMS: [&str; 5] = ["a", "ab", "ab", "abc", "abcd"];
            fn toggled_view(aria_hidden: bool) -> Element {
                let mut step = use_signal(|| 0usize);
                use_input(true, move |_| step += 1);
                let hidden = matches!(step(), 1 | 4);
                let items = ITEMS[step()];
                rsx! {
                    row {
                        display: if hidden && !aria_hidden { "none" } else { "flex" },
                        aria_hidden: hidden && aria_hidden,
                        permanent {
                            for ch in items.chars() {
                                text { key: "{ch}", "{ch}" }
                            }
                        }
                    }
                    row {
                        text { "live" }
                        row { display: if hidden { "none" } else { "flex" }, text { "mid" } }
                        text { "{step}" }
                    }
                }
            }
            let options = Options {
                interactive: true,
                stdout_is_tty: false,
                screen_reader: true,
                columns: 40,
                ..Options::default()
            };
            let first_tape = Tape::default();
            let first_app = Renderer::mount(
                VirtualDom::new_with_props(static_view, direction),
                first_tape.clone(),
                options,
            )
            .unwrap();
            let first = String::from_utf8(first_tape.0.take()).unwrap();
            first_app.unmount().unwrap();

            let toggled_tape = Tape::default();
            let mut toggled_app = Renderer::mount(
                VirtualDom::new_with_props(toggled_view, aria_hidden),
                toggled_tape.clone(),
                options,
            )
            .unwrap();
            let mut toggled = vec![String::from_utf8(toggled_tape.0.take()).unwrap()];
            for _ in 1..ITEMS.len() {
                toggled_app
                    .input(Input::Key(Key::press(KeyCode::Enter)))
                    .unwrap();
                toggled.push(String::from_utf8(toggled_tape.0.take()).unwrap());
            }
            toggled_app.unmount().unwrap();
            Run {
                direction,
                aria_hidden,
                first,
                toggled,
            }
        }

        fn verify(
            Run {
                direction,
                aria_hidden,
                first,
                toggled,
            }: Run,
        ) -> Result<(), String> {
            let prefix = match direction {
                "column" => "one\ntwo\n",
                "column-reverse" => "two\none\n",
                "row" => "one two\n",
                _ => "two one\n",
            };
            let expected_first = format!("{prefix}a b\nr2 c2\nc1 r1");
            if first != expected_first {
                return Err(format!(
                    "{direction} produced {first:?}, expected {expected_first:?}"
                ));
            }
            let expected_toggled = if aria_hidden {
                vec![
                    "a\nlive mid 0",
                    "\x1b[2K\x1b[Glive 1",
                    "\x1b[2K\x1b[Ga\nb\nlive mid 2",
                    "\x1b[2K\x1b[Gc\nlive mid 3",
                    "\x1b[2K\x1b[Glive 4",
                ]
            } else {
                vec![
                    "a\nlive mid 0",
                    "\x1b[2K\x1b[Glive 1",
                    "\x1b[2K\x1b[Glive mid 2",
                    "\x1b[2K\x1b[Gc\nlive mid 3",
                    "\x1b[2K\x1b[Glive 4",
                ]
            };
            if toggled != expected_toggled {
                return Err(format!(
                    "aria_hidden={aria_hidden} produced {toggled:?}, expected {expected_toggled:?}"
                ));
            }
            Ok(())
        }

        for (i, direction) in ["column", "column-reverse", "row", "row-reverse"]
            .into_iter()
            .enumerate()
        {
            verify(capture(direction, i % 2 == 1))?;
        }
        Ok(())
    }
}
