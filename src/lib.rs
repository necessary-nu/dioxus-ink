#![doc = include_str!("../README.md")]
mod access;
mod ansi;
mod aria_state;
mod frame;
pub mod graphics;
pub mod input;
pub mod layout;
pub mod output;
pub mod runtime;
mod selection;
mod style;
mod text;
pub use aria_state::AriaState;
pub use frame::{Cell, Frame, Hyperlink, Metrics, TextStyle};
pub use graphics::{GraphicPlacement, GraphicsProtocol, PixelImage, encode_kitty, encode_sixel};
pub use selection::{SelectionStyle, TextSelection, osc52_copy};
pub use style::BorderStyle;
pub use text::{LineTransform, TextTransform};
pub mod tree;

/// Import this prelude to use terminal elements in Dioxus components.
pub mod prelude {
    pub use crate::input::{
        Focus, FocusManager, FocusOptions, Input, InputOptions, Key, KeyCode, KeyKind, KittyFlags,
        KittyKeyboardMode, KittyKeyboardOptions, KittyModifiers, Mouse, MouseButton, MouseKind,
        use_focus, use_focus_manager, use_input, use_input_with_text, use_mouse, use_paste,
    };
    pub use crate::output::{Options, use_static_items};
    pub use crate::runtime::{
        BoxMetrics, BoxRef, ConsoleStream, ConsoleWriter, ErrorOverview, ErrorReport,
        EventPriority, ExitResult, ExitValue, ExitWaiter, InputStream, KeyedOutput, LayoutCleanup,
        LayoutEffectOutput, OutputKey, OutputStream, REUSE_WARNING, RenderFlush, Renderer, Root,
        Session, SessionOutput, SharedOutput, StackFrame, Stdin, SuspendFuture, TerminalSuspension,
        Transition, console_debug, console_error, console_info, console_log, console_warn,
        console_write, current_update_priority, discrete_updates, measure_element, render,
        render_with_streams, run, start_transition, try_render_dom_to_string, use_animation,
        use_app, use_box_metrics, use_box_ref, use_cursor, use_deferred_value,
        use_is_screen_reader_enabled, use_layout_effect, use_stderr, use_stdin, use_stdin_data,
        use_stdout, use_transition, use_window_size, with_console_sink,
    };
    pub use crate::runtime::{use_cell_size, use_graphics_protocol};
    pub use crate::{
        AriaState, BorderStyle, GraphicPlacement, GraphicsProtocol, PixelImage, SelectionStyle,
        TextSelection, TextTransform,
        layout::{render_to_string, try_render_to_string},
        style::TerminalAttributes,
        tree::TerminalTree,
    };
    // Dioxus 0.8 expands every lowercase RSX tag through the name `html`.
    #[doc(hidden)]
    pub use crate::elements as html;
    pub use dioxus_core::prelude::*;
}

#[doc(hidden)]
pub mod elements {
    use dioxus_core::dioxus_vdom::view::{ElementBuilder, ElementTag, element_builder};

    // [spec:dtui:req:elements.rsx]
    macro_rules! terminal_element {
        ($name:ident, $tag:ident) => {
            pub enum $tag {}

            impl ElementTag for $tag {
                const NAME: &'static str = stringify!($name);
            }

            #[allow(non_upper_case_globals)]
            pub const $name: ElementBuilder<$tag, (), ()> = element_builder();
        };
    }

    terminal_element!(row, Row);
    terminal_element!(column, Column);
    terminal_element!(text, Text);
    terminal_element!(newline, Newline);
    terminal_element!(spacer, Spacer);
    terminal_element!(transform, Transform);
    terminal_element!(permanent, Permanent);

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Tag {
        Row,
        Column,
        Text,
        Newline,
        Spacer,
        Transform,
        Permanent,
    }

    impl Tag {
        // [spec:dtui:req:elements.rsx]
        pub fn from_name(name: &str) -> Option<Self> {
            match name {
                Row::NAME => Some(Self::Row),
                Column::NAME => Some(Self::Column),
                Text::NAME => Some(Self::Text),
                Newline::NAME => Some(Self::Newline),
                Spacer::NAME => Some(Self::Spacer),
                Transform::NAME => Some(Self::Transform),
                Permanent::NAME => Some(Self::Permanent),
                _ => None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::elements::Tag;

    #[test]
    fn recognizes_terminal_tags_by_wire_name() {
        assert_eq!(Tag::from_name("column"), Some(Tag::Column));
        assert_eq!(Tag::from_name("row"), Some(Tag::Row));
        assert_eq!(Tag::from_name("text"), Some(Tag::Text));
    }

    #[test]
    fn rejects_unknown_and_misnamed_tags() {
        for name in ["", "div", "Row", "text ", "text-input"] {
            assert_eq!(Tag::from_name(name), None, "{name:?}");
        }
    }
}
