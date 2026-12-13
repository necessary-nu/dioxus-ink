use super::{Depth, Frame, Kind, NodeId, Target, TerminalTree};
pub use crate::runtime::{render_to_string, try_render_to_string};
#[cfg(test)]
use dioxus_core::prelude::{Element, VirtualDom};
use std::io;

#[cfg(test)]
pub(super) fn render_string(
    app: fn() -> Element,
    columns: usize,
    depth: Depth,
) -> io::Result<String> {
    crate::runtime::string::render_string_at_depth(VirtualDom::new(app), columns, depth)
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
        Ok(self.layout_roots(columns, target, None))
    }

    // [spec:dtui:req:ink.text.children]
    pub(crate) fn validate_text(
        &self,
        children: &[NodeId],
        inline: bool,
        reader: bool,
    ) -> io::Result<()> {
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
