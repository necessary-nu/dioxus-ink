use crossterm::terminal;
use std::{env, io};

#[cfg(unix)]
fn stream_size(stream: impl std::os::fd::AsFd) -> Option<(u16, u16)> {
    let size = rustix::termios::tcgetwinsize(stream).ok()?;
    (size.ws_col > 0 && size.ws_row > 0).then_some((size.ws_col, size.ws_row))
}

#[cfg(unix)]
fn stream_cell_pixels(stream: impl std::os::fd::AsFd) -> Option<(u16, u16)> {
    let size = rustix::termios::tcgetwinsize(stream).ok()?;
    if size.ws_col > 0 && size.ws_row > 0 && size.ws_xpixel > 0 && size.ws_ypixel > 0 {
        let cw = (size.ws_xpixel / size.ws_col).clamp(4, 64);
        let ch = (size.ws_ypixel / size.ws_row).clamp(8, 128);
        return Some((cw, ch));
    }
    None
}

pub(super) fn cell_pixel_size() -> (u16, u16) {
    #[cfg(unix)]
    if let Some(px) = stream_cell_pixels(io::stdout()).or_else(|| stream_cell_pixels(io::stderr()))
    {
        return px;
    }
    (10, 20)
}

pub(super) fn output_size() -> Option<(usize, usize)> {
    // A redirected application can have a controlling terminal distinct from stdout.
    #[cfg(unix)]
    let output = stream_size(io::stdout()).or_else(|| stream_size(io::stderr()));
    #[cfg(not(unix))]
    let output = {
        use io::IsTerminal;
        (io::stdout().is_terminal() || io::stderr().is_terminal())
            .then(|| terminal::size().ok())
            .flatten()
            .filter(|&(w, h)| w > 0 && h > 0)
    };
    output.map(|(columns, rows)| (columns.into(), rows.into()))
}

pub(super) fn detect() -> (usize, usize) {
    if let Some(size) = output_size() {
        return size;
    }
    if let (Ok(columns), Ok(rows)) = (env::var("COLUMNS"), env::var("LINES"))
        && !columns.is_empty()
        && !rows.is_empty()
    {
        return (
            columns.parse::<u16>().unwrap_or_default().into(),
            rows.parse::<u16>().unwrap_or_default().into(),
        );
    }
    let (columns, rows) = terminal::size().unwrap_or_default();
    (columns.into(), rows.into())
}

// [spec:dtui:req:ink.hooks.window]
pub(super) fn resolve(
    columns: usize,
    rows: usize,
    fallback: impl FnOnce() -> (usize, usize),
) -> (usize, usize) {
    if columns > 0 && rows > 0 {
        return (columns, rows);
    }
    let (width, height) = fallback();
    let dimension = |reported, detected, default| {
        if reported > 0 {
            reported
        } else if detected > 0 {
            detected
        } else {
            default
        }
    };
    (dimension(columns, width, 80), dimension(rows, height, 24))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    // [spec:dtui:req:ink.hooks.window/test]
    #[test]
    fn missing_dimensions_fall_back_independently() -> Result<(), String> {
        struct Sizes {
            windows: [(usize, usize); 6],
            probes: usize,
        }
        type Size = (usize, usize);
        fn measure(samples: [(Size, Size); 6]) -> Sizes {
            let mut probes = 0;
            let windows = samples.map(|((columns, rows), detected)| {
                resolve(columns, rows, || {
                    probes += 1;
                    detected
                })
            });
            Sizes { windows, probes }
        }
        fn check(Sizes { windows, probes }: Sizes) -> Result<(), String> {
            if probes != 5 {
                return Err(format!(
                    "expected one probe per incomplete pair, saw {probes}"
                ));
            }
            if windows != [(92, 33), (110, 17), (65, 42), (80, 40), (90, 24), (80, 24)] {
                return Err(format!("incorrect window sizes {windows:?}"));
            }
            Ok(())
        }
        check(measure([
            ((92, 33), (110, 42)),
            ((0, 17), (110, 42)),
            ((65, 0), (110, 42)),
            ((0, 0), (0, 40)),
            ((0, 0), (90, 0)),
            ((0, 0), (0, 0)),
        ]))
    }

    #[test]
    fn resize_updates_hook_and_layout_together() {
        fn dimensions() -> Element {
            let (columns, rows) = use_window_size();
            rsx! { text { "{columns}x{rows}" } }
        }
        let mut renderer = Renderer::mount(
            VirtualDom::new(dimensions),
            io::sink(),
            Options {
                columns: 31,
                rows: 8,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(renderer.frame.plain(), "31x8");
        for (columns, rows) in [(31, 5), (21, 5), (22, 8)] {
            renderer.resize(columns, rows).unwrap();
            assert_eq!(renderer.frame.plain(), format!("{columns}x{rows}"));
            assert_eq!(renderer.frame.rows[0].len(), columns);
        }
        renderer.unmount().unwrap();
    }
}
