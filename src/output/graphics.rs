use super::Output;
use crate::{
    GraphicPlacement, GraphicsProtocol,
    ansi::move_to,
    graphics::{KITTY_CLEAR_ALL, encode_kitty, encode_sixel},
};
use std::io::Write;

impl<W: Write> Output<W> {
    pub(super) fn effective_graphics(&self) -> GraphicsProtocol {
        self.options
            .graphics
            .resolve(self.options.interactive && self.options.stdout_is_tty && !self.options.debug)
    }

    pub(super) fn emit_graphics_before_redraw(
        &mut self,
        out: &mut String,
        graphics: &[GraphicPlacement],
    ) {
        if self.effective_graphics() == GraphicsProtocol::Kitty
            && !self.last_graphics.is_empty()
            && self.last_graphics != graphics
        {
            out.push_str(KITTY_CLEAR_ALL);
        }
    }

    pub(super) fn emit_graphics_after_redraw(
        &mut self,
        out: &mut String,
        graphics: &[GraphicPlacement],
        force_sixel: bool,
    ) {
        let protocol = self.effective_graphics();
        if protocol == GraphicsProtocol::None {
            self.last_graphics.clear();
            return;
        }
        let placements_changed = self.last_graphics != graphics;
        let should_emit = match protocol {
            GraphicsProtocol::Kitty => placements_changed,
            GraphicsProtocol::Sixel => placements_changed || force_sixel,
            GraphicsProtocol::Auto | GraphicsProtocol::None => false,
        };
        if !should_emit {
            return;
        }
        for placement in graphics {
            let payload = match protocol {
                GraphicsProtocol::Sixel => {
                    encode_sixel(&placement.image, placement.src_y_px, placement.src_h_px)
                }
                GraphicsProtocol::Kitty => encode_kitty(
                    &placement.image,
                    placement.src_y_px,
                    placement.src_h_px,
                    placement.cols,
                    placement.rows,
                ),
                GraphicsProtocol::Auto | GraphicsProtocol::None => String::new(),
            };
            if payload.is_empty() {
                continue;
            }
            out.push_str("\x1b7");
            move_to(out, self.cursor_row, placement.y, placement.x);
            out.push_str(&payload);
            out.push_str("\x1b8");
        }
        self.last_graphics = graphics.to_vec();
    }

    pub(super) fn push_graphics_teardown(&mut self) {
        if self.effective_graphics() == GraphicsProtocol::Kitty && !self.last_graphics.is_empty() {
            self.shutdown_steps
                .push_back(KITTY_CLEAR_ALL.as_bytes().to_vec());
        }
        self.last_graphics.clear();
    }
}
