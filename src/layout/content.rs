use super::{Depth, Frame, Kind, NodeId, Target, TerminalTree};
use dioxus_core::prelude::{Element, VirtualDom};
use std::io;

/// Panics on invalid text nesting. Use [`try_render_to_string`] to handle this error.
pub fn render_to_string(app: fn() -> Element, columns: usize) -> String {
    try_render_to_string(app, columns).unwrap_or_else(|error| panic!("{error}"))
}

/// Returns an invalid-input error if the component tree violates inline nesting rules.
pub fn try_render_to_string(app: fn() -> Element, columns: usize) -> io::Result<String> {
    render_string(app, columns, Depth::detect(Depth::Plain))
}

pub(super) fn render_string(
    app: fn() -> Element,
    columns: usize,
    depth: Depth,
) -> io::Result<String> {
    let mut dom = VirtualDom::new(app);
    let context = dom.in_scope(dioxus_core::prelude::ScopeId::ROOT, || {
        crate::runtime::App::new(crate::output::Options {
            columns,
            // Ink's string renderer has no live accessibility context.
            screen_reader: false,
            ..Default::default()
        })
    });
    dom.provide_root_context(context);
    let mut tree = TerminalTree::default();
    dom.rebuild(&mut tree);
    tree.validate_text(tree.roots(), false, false)?;
    let mut lines = Vec::new();
    let target = Target::String(depth);
    for (group, ids) in tree.pending(&Default::default(), false) {
        if ids.is_empty() {
            continue;
        }
        let frame = tree.layout_roots(&[group], columns, target, Some((group, ids)));
        lines.extend(frame.string_rows());
    }
    let live = tree.layout_roots(tree.roots(), columns, target, None);
    lines.extend(live.string_rows());
    Ok(lines.join("\n"))
}

impl TerminalTree {
    /// Validate the complete mounted tree, including permanent and hidden content.
    pub fn try_layout(&self, columns: usize, rows: usize) -> io::Result<Frame> {
        self.layout_at_depth(columns, rows, Depth::TrueColor, false)
    }

    pub(crate) fn layout_at_depth(
        &self,
        columns: usize,
        rows: usize,
        depth: Depth,
        reader: bool,
    ) -> io::Result<Frame> {
        self.validate_text(self.roots(), false, reader)?;
        let target = if reader {
            Target::Reader(rows)
        } else {
            Target::Viewport(rows, depth)
        };
        Ok(self.layout_roots(self.roots(), columns, target, None))
    }

    // [spec:dtui:req:ink.text.children]
    fn validate_text(&self, children: &[NodeId], inline: bool, reader: bool) -> io::Result<()> {
        for &id in children {
            let node = &self[id];
            if reader && node.skip_reader_children() {
                continue;
            }
            if let Kind::Text(value) = &node.kind {
                if !inline && !value.is_empty() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("Text string \"{value}\" must be rendered inside <Text> component"),
                    ));
                }
                continue;
            }
            let text = matches!(node.tag(), Some("text" | "transform" | "newline"));
            if inline && !text {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "<Box> can’t be nested inside <Text> component",
                ));
            }
            self.validate_text(&node.children, text, reader)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;
    use std::io;

    // [spec:dtui:req:ink.text.children/test]
    #[test]
    fn child_presence_and_invalid_nesting() -> Result<(), String> {
        struct Content {
            rendered: io::Result<String>,
            expected: Result<&'static str, &'static str>,
        }
        fn inspect(app: fn() -> Element, expected: Result<&'static str, &'static str>) -> Content {
            Content {
                rendered: try_render_to_string(app, 16),
                expected,
            }
        }
        fn check(Content { rendered, expected }: Content) -> Result<(), String> {
            match (&rendered, expected) {
                (Ok(line), Ok(want)) if line == want => Ok(()),
                (Err(e), Err(want))
                    if e.kind() == io::ErrorKind::InvalidInput && e.to_string() == want =>
                {
                    Ok(())
                }
                _ => Err(format!("expected {expected:?}, got {rendered:?}")),
            }
        }
        check(inspect(
            || rsx! { row { gap: 1, text { "a" } text {} text { "b" } text { "" } text { "c" } } },
            Ok("a b  c"),
        ))?;
        check(inspect(
            || rsx! { permanent { row { "raw" } } },
            Err("Text string \"raw\" must be rendered inside <Text> component"),
        ))?;
        check(inspect(
            || rsx! { text { transform { spacer {} } } },
            Err("<Box> can’t be nested inside <Text> component"),
        ))
    }
}
