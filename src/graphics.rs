use crate::selection::base64_encode;
use dioxus_core::dioxus_vdom::{AttributeValue, IntoAttributeValue};
use std::{
    collections::HashMap,
    env,
    sync::{Arc, Mutex, OnceLock},
};

pub(crate) const KITTY_CLEAR_ALL: &str = "\x1b_Ga=d,d=a,q=2\x1b\\";

/// Terminal inline image protocol used for [`PixelImage`] boxes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GraphicsProtocol {
    #[default]
    Auto,
    Sixel,
    Kitty,
    None,
}

impl GraphicsProtocol {
    /// Resolve [`GraphicsProtocol::Auto`] against the active terminal environment.
    pub fn resolve(self, interactive_tty: bool) -> Self {
        if !interactive_tty {
            return Self::None;
        }
        match self {
            Self::Auto => Self::detect(),
            other => other,
        }
    }

    pub fn detect() -> Self {
        Self::detect_from_env(
            env::var("DIOXUS_INK_GRAPHICS").ok().as_deref(),
            env::var("TERM").ok().as_deref(),
            env::var("TERM_PROGRAM").ok().as_deref(),
            env::var("LC_TERMINAL").ok().as_deref(),
            env::var_os("KITTY_WINDOW_ID").is_some(),
            env::var_os("GHOSTTY_RESOURCES_DIR").is_some(),
            env::var_os("WEZTERM_EXECUTABLE").is_some(),
        )
    }

    fn detect_from_env(
        override_env: Option<&str>,
        term: Option<&str>,
        program: Option<&str>,
        lc_terminal: Option<&str>,
        has_kitty_id: bool,
        has_ghostty_dir: bool,
        has_wezterm: bool,
    ) -> Self {
        if let Some(ov) = override_env {
            match ov.trim().to_ascii_lowercase().as_str() {
                "kitty" => return Self::Kitty,
                "sixel" => return Self::Sixel,
                "none" | "off" | "0" | "false" => return Self::None,
                _ => {}
            }
        }
        let term = term.unwrap_or_default();
        let program = program.unwrap_or_default();
        if term == "dumb" {
            return Self::None;
        }
        if has_kitty_id
            || has_ghostty_dir
            || matches!(term, "xterm-kitty" | "xterm-ghostty")
            || program.eq_ignore_ascii_case("kitty")
            || program.eq_ignore_ascii_case("ghostty")
        {
            return Self::Kitty;
        }
        if program == "iTerm.app"
            || lc_terminal == Some("iTerm2")
            || program == "WezTerm"
            || has_wezterm
            || term.starts_with("foot")
            || term.starts_with("mlterm")
            || term.starts_with("contour")
            || program.eq_ignore_ascii_case("contour")
            || program.eq_ignore_ascii_case("konsole")
        {
            return Self::Sixel;
        }
        Self::None
    }
}

/// RGBA8 raster image attached to a terminal box via the `graphic` attribute.
#[derive(Clone, Debug)]
pub struct PixelImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
    pub bg: Option<[u8; 3]>,
    id: u64,
}

impl PartialEq for PixelImage {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.width == other.width
            && self.height == other.height
            && self.bg == other.bg
    }
}

impl Eq for PixelImage {}

impl PixelImage {
    pub fn from_rgba(width: u32, height: u32, mut rgba: Vec<u8>) -> Self {
        let expected = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        rgba.resize(expected, 0);
        let id = hash_image(width, height, None, &rgba);
        Self {
            width,
            height,
            rgba: Arc::from(rgba),
            bg: None,
            id,
        }
    }

    /// Background RGB used to alpha-composite semi-transparent pixels for Sixel output.
    pub fn with_background(mut self, rgb: [u8; 3]) -> Self {
        self.bg = Some(rgb);
        self.id = hash_image(self.width, self.height, self.bg, &self.rgba);
        self
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    /// Terminal cell dimensions `(cols, rows)` needed to fit this image without distortion.
    pub fn cell_size(&self, cell_px: (u16, u16)) -> (usize, usize) {
        let cw = usize::from(cell_px.0.max(1));
        let ch = usize::from(cell_px.1.max(1));
        let cols = (self.width as usize).div_ceil(cw).max(1);
        let rows = (self.height as usize).div_ceil(ch).max(1);
        (cols, rows)
    }

    pub(crate) fn from_node(node: &crate::tree::Node) -> Option<Self> {
        let AttributeValue::Any(value) = node.attr("graphic")? else {
            return None;
        };
        value.as_ref().as_any().downcast_ref::<Self>().cloned()
    }
}

impl IntoAttributeValue for PixelImage {
    fn into_value(self) -> AttributeValue {
        AttributeValue::any_value(self)
    }
}

/// Laid-out visible graphic region on a [`crate::Frame`], after scroll clipping.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphicPlacement {
    pub x: usize,
    pub y: usize,
    pub cols: usize,
    pub rows: usize,
    pub src_y_px: u32,
    pub src_h_px: u32,
    pub image: PixelImage,
}

fn hash_image(width: u32, height: u32, bg: Option<[u8; 3]>, rgba: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x100000001b3);
        }
    };
    mix(&width.to_le_bytes());
    mix(&height.to_le_bytes());
    if let Some(rgb) = bg {
        mix(&[1]);
        mix(&rgb);
    } else {
        mix(&[0]);
    }
    mix(rgba);
    hash
}

fn composite_pixel(px: &[u8], bg: Option<[u8; 3]>) -> Option<[u8; 3]> {
    let a = u16::from(px[3]);
    if let Some([br, bg_g, bb]) = bg {
        let inv = 255 - a;
        let r = ((u16::from(px[0]) * a + u16::from(br) * inv + 127) / 255) as u8;
        let g = ((u16::from(px[1]) * a + u16::from(bg_g) * inv + 127) / 255) as u8;
        let b = ((u16::from(px[2]) * a + u16::from(bb) * inv + 127) / 255) as u8;
        Some([r, g, b])
    } else if a < 16 {
        None
    } else {
        Some([px[0], px[1], px[2]])
    }
}

fn median_cut_palette(counts: Vec<([u8; 3], u32)>, max_colors: usize) -> Vec<[u8; 3]> {
    if counts.is_empty() || max_colors == 0 {
        return Vec::new();
    }
    let mut boxes = vec![counts];
    while boxes.len() < max_colors {
        let split_idx = boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| b.len() > 1)
            .max_by_key(|(_, b)| {
                let (mut min_c, mut max_c) = ([255u8; 3], [0u8; 3]);
                for &(rgb, _) in *b {
                    for ch in 0..3 {
                        min_c[ch] = min_c[ch].min(rgb[ch]);
                        max_c[ch] = max_c[ch].max(rgb[ch]);
                    }
                }
                (0..3)
                    .map(|ch| u32::from(max_c[ch] - min_c[ch]))
                    .max()
                    .unwrap_or(0)
            })
            .map(|(i, _)| i);
        let Some(idx) = split_idx else {
            break;
        };
        let mut bucket = boxes.swap_remove(idx);
        let (mut min_c, mut max_c) = ([255u8; 3], [0u8; 3]);
        for &(rgb, _) in &bucket {
            for ch in 0..3 {
                min_c[ch] = min_c[ch].min(rgb[ch]);
                max_c[ch] = max_c[ch].max(rgb[ch]);
            }
        }
        let axis = (0..3).max_by_key(|&ch| max_c[ch] - min_c[ch]).unwrap_or(0);
        bucket.sort_unstable_by_key(|&(rgb, _)| rgb[axis]);
        let mid = bucket.len() / 2;
        let right = bucket.split_off(mid);
        boxes.push(bucket);
        boxes.push(right);
    }
    boxes
        .into_iter()
        .map(|bucket| {
            let (mut r, mut g, mut b, mut total) = (0u64, 0u64, 0u64, 0u64);
            for (rgb, count) in bucket {
                let w = u64::from(count);
                r += u64::from(rgb[0]) * w;
                g += u64::from(rgb[1]) * w;
                b += u64::from(rgb[2]) * w;
                total += w;
            }
            let denom = total.max(1);
            [(r / denom) as u8, (g / denom) as u8, (b / denom) as u8]
        })
        .collect()
}

fn nearest_palette_index(rgb: [u8; 3], palette: &[(u8, [u8; 3])]) -> u8 {
    let mut best_idx = 0u8;
    let mut best_dist = u32::MAX;
    for &(idx, prgb) in palette {
        let dr = i32::from(rgb[0]) - i32::from(prgb[0]);
        let dg = i32::from(rgb[1]) - i32::from(prgb[1]);
        let db = i32::from(rgb[2]) - i32::from(prgb[2]);
        let dist = (dr * dr + dg * dg + db * db) as u32;
        if dist < best_dist {
            best_dist = dist;
            best_idx = idx;
            if dist == 0 {
                break;
            }
        }
    }
    best_idx
}

fn build_sixel_pixels(
    image: &PixelImage,
    src_y: u32,
    src_h: u32,
) -> (Vec<Option<u8>>, Vec<(u8, [u8; 3])>) {
    let w = image.width as usize;
    let h = src_h as usize;
    let mut hist: HashMap<[u8; 3], u32> = HashMap::new();
    let mut composited = Vec::with_capacity(w * h);

    for row in 0..h {
        let y = src_y as usize + row;
        let row_off = y * w * 4;
        for x in 0..w {
            let off = row_off + x * 4;
            let px = composite_pixel(&image.rgba[off..off + 4], image.bg);
            if let Some(rgb) = px {
                *hist.entry(rgb).or_insert(0) += 1;
            }
            composited.push(px);
        }
    }

    if hist.len() <= 255 {
        let mut entries: Vec<([u8; 3], u32)> = hist.into_iter().collect();
        entries.sort_unstable_by_key(|&(rgb, _)| rgb);
        let mut map = HashMap::with_capacity(entries.len());
        let mut palette = Vec::with_capacity(entries.len());
        for (i, (rgb, _)) in entries.into_iter().enumerate() {
            let idx = i as u8;
            map.insert(rgb, idx);
            palette.push((idx, rgb));
        }
        let indexed = composited
            .into_iter()
            .map(|px| px.and_then(|rgb| map.get(&rgb).copied()))
            .collect();
        return (indexed, palette);
    }

    // Pin exact image background to slot 0 so card backgrounds never shift under quantization.
    let mut palette: Vec<(u8, [u8; 3])> = Vec::with_capacity(255);
    if let Some(bg) = image.bg {
        hist.remove(&bg);
        palette.push((0, bg));
    }
    let remaining_slots = 255 - palette.len();
    let adaptive = median_cut_palette(hist.into_iter().collect(), remaining_slots);
    for rgb in adaptive {
        let idx = palette.len() as u8;
        palette.push((idx, rgb));
    }

    let mut nearest_cache: HashMap<[u8; 3], u8> = HashMap::new();
    let indexed = composited
        .into_iter()
        .map(|px| {
            px.map(|rgb| {
                *nearest_cache
                    .entry(rgb)
                    .or_insert_with(|| nearest_palette_index(rgb, &palette))
            })
        })
        .collect();
    (indexed, palette)
}

fn push_rle(out: &mut String, ch: char, count: usize) {
    if count >= 4 {
        use std::fmt::Write;
        let _ = write!(out, "!{count}{ch}");
    } else {
        for _ in 0..count {
            out.push(ch);
        }
    }
}

fn encoded_cache() -> &'static Mutex<HashMap<(u8, u64, u32, u32, usize, usize), String>> {
    static CACHE: OnceLock<Mutex<HashMap<(u8, u64, u32, u32, usize, usize), String>>> =
        OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cached_encode(key: (u8, u64, u32, u32, usize, usize), build: impl FnOnce() -> String) -> String {
    if let Ok(guard) = encoded_cache().lock()
        && let Some(hit) = guard.get(&key)
    {
        return hit.clone();
    }
    let out = build();
    if let Ok(mut guard) = encoded_cache().lock() {
        if guard.len() >= 128
            && let Some(oldest) = guard.keys().next().copied()
        {
            guard.remove(&oldest);
        }
        guard.insert(key, out.clone());
    }
    out
}

/// Encode `image` (optionally cropped to `src_y..src_y + src_h`) as a Sixel DCS sequence.
pub fn encode_sixel(image: &PixelImage, src_y: u32, src_h: u32) -> String {
    let w = image.width as usize;
    let clamped_y = src_y.min(image.height);
    let h = src_h.min(image.height.saturating_sub(clamped_y)) as usize;
    if w == 0 || h == 0 {
        return String::new();
    }
    cached_encode((1, image.id(), clamped_y, h as u32, 0, 0), || {
        encode_sixel_uncached(image, clamped_y, h)
    })
}

fn encode_sixel_uncached(image: &PixelImage, clamped_y: u32, h: usize) -> String {
    let w = image.width as usize;
    let (pixels, palette) = build_sixel_pixels(image, clamped_y, h as u32);
    use std::fmt::Write;
    let mut out = String::with_capacity(w * h / 2 + 128);
    let _ = write!(out, "\x1bP0;1;0q\"1;1;{w};{h}");
    for (idx, [r, g, b]) in &palette {
        let rp = (u32::from(*r) * 100 + 127) / 255;
        let gp = (u32::from(*g) * 100 + 127) / 255;
        let bp = (u32::from(*b) * 100 + 127) / 255;
        let _ = write!(out, "#{idx};2;{rp};{gp};{bp}");
    }
    let mut band_colors = Vec::new();
    let mut present = [false; 256];
    let bands = h.div_ceil(6);
    for band in 0..bands {
        let y0 = band * 6;
        let y_end = (y0 + 6).min(h);
        band_colors.clear();
        present.fill(false);
        for y in y0..y_end {
            for x in 0..w {
                if let Some(c) = pixels[y * w + x]
                    && !present[usize::from(c)]
                {
                    present[usize::from(c)] = true;
                    band_colors.push(c);
                }
            }
        }
        band_colors.sort_unstable();
        for (ci, &color) in band_colors.iter().enumerate() {
            if ci > 0 {
                out.push('$');
            }
            let _ = write!(out, "#{color}");
            let mut last_non_zero = 0usize;
            for x in (0..w).rev() {
                if (y0..y_end).any(|y| pixels[y * w + x] == Some(color)) {
                    last_non_zero = x + 1;
                    break;
                }
            }
            let mut run_ch = '?';
            let mut run_len = 0usize;
            for x in 0..last_non_zero {
                let mut mask = 0u8;
                for (bit, y) in (y0..y_end).enumerate() {
                    if pixels[y * w + x] == Some(color) {
                        mask |= 1 << bit;
                    }
                }
                let ch = char::from(0x3f + mask);
                if run_len == 0 {
                    run_ch = ch;
                    run_len = 1;
                } else if ch == run_ch {
                    run_len += 1;
                } else {
                    push_rle(&mut out, run_ch, run_len);
                    run_ch = ch;
                    run_len = 1;
                }
            }
            if run_len > 0 {
                push_rle(&mut out, run_ch, run_len);
            }
        }
        if band + 1 < bands {
            out.push('-');
        }
    }
    out.push_str("\x1b\\");
    out
}

/// Encode `image` (optionally cropped to `src_y..src_y + src_h`) as Kitty Graphics APC chunks.
pub fn encode_kitty(
    image: &PixelImage,
    src_y: u32,
    src_h: u32,
    cols: usize,
    rows: usize,
) -> String {
    let w = image.width as usize;
    let clamped_y = src_y.min(image.height);
    let h = src_h.min(image.height.saturating_sub(clamped_y)) as usize;
    if w == 0 || h == 0 || cols == 0 || rows == 0 {
        return String::new();
    }
    cached_encode((2, image.id(), clamped_y, h as u32, cols, rows), || {
        let start = (clamped_y as usize) * w * 4;
        let end = start + h * w * 4;
        let b64 = base64_encode(&image.rgba[start..end]);
        let bytes = b64.as_bytes();
        let total_chunks = bytes.len().div_ceil(4096).max(1);
        use std::fmt::Write;
        let mut out = String::with_capacity(b64.len() + total_chunks * 48);
        for (idx, chunk) in bytes.chunks(4096).enumerate() {
            let more = usize::from(idx + 1 < total_chunks);
            let payload = std::str::from_utf8(chunk).unwrap_or_default();
            if idx == 0 {
                let _ = write!(
                    out,
                    "\x1b_Ga=T,f=32,s={w},v={h},c={cols},r={rows},C=1,q=2,m={more};{payload}\x1b\\"
                );
            } else {
                let _ = write!(out, "\x1b_Gm={more};{payload}\x1b\\");
            }
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{output::Options, prelude::*, runtime::Renderer};
    use std::io;

    #[test]
    fn detects_kitty_ghostty_sixel_and_overrides() {
        assert_eq!(
            GraphicsProtocol::detect_from_env(
                None,
                Some("xterm-kitty"),
                None,
                None,
                true,
                false,
                false
            ),
            GraphicsProtocol::Kitty
        );
        assert_eq!(
            GraphicsProtocol::detect_from_env(
                None,
                Some("xterm-ghostty"),
                Some("ghostty"),
                None,
                false,
                true,
                false
            ),
            GraphicsProtocol::Kitty
        );
        assert_eq!(
            GraphicsProtocol::detect_from_env(
                None,
                Some("xterm-256color"),
                Some("iTerm.app"),
                Some("iTerm2"),
                false,
                false,
                false
            ),
            GraphicsProtocol::Sixel
        );
        assert_eq!(
            GraphicsProtocol::detect_from_env(None, Some("foot"), None, None, false, false, false),
            GraphicsProtocol::Sixel
        );
        assert_eq!(
            GraphicsProtocol::detect_from_env(
                Some("kitty"),
                Some("xterm-256color"),
                Some("iTerm.app"),
                None,
                false,
                false,
                false
            ),
            GraphicsProtocol::Kitty
        );
        assert_eq!(
            GraphicsProtocol::detect_from_env(
                None,
                Some("dumb"),
                Some("iTerm.app"),
                None,
                false,
                false,
                false
            ),
            GraphicsProtocol::None
        );
    }

    #[test]
    fn encodes_sixel_and_kitty_with_vertical_crop() {
        let mut rgba = Vec::new();
        for y in 0..12 {
            for _ in 0..8 {
                let px = if y < 6 {
                    [242, 167, 184, 255]
                } else {
                    [166, 184, 245, 255]
                };
                rgba.extend_from_slice(&px);
            }
        }
        let img = PixelImage::from_rgba(8, 12, rgba).with_background([28, 30, 61]);
        assert_eq!(img.cell_size((8, 12)), (1, 1));

        let sixel = encode_sixel(&img, 6, 6);
        assert!(sixel.starts_with("\x1bP0;1;0q\"1;1;8;6"));
        assert!(sixel.ends_with("\x1b\\"));
        assert!(sixel.contains("#0;2;65;72;96"));
        assert!(!sixel.contains('\n'));

        let kitty = encode_kitty(&img, 6, 6, 2, 1);
        assert!(kitty.starts_with("\x1b_Ga=T,f=32,s=8,v=6,c=2,r=1,C=1,q=2,m=0;"));
        assert!(kitty.ends_with("\x1b\\"));
    }

    #[test]
    fn clips_scrolled_graphics_and_emits_sixel_or_kitty() -> io::Result<()> {
        let img = PixelImage::from_rgba(20, 40, vec![200u8; 20 * 40 * 4]);

        fn view((img, offset): (PixelImage, usize)) -> Element {
            rsx! {
                column { height: 2, overflow_y: "hidden", content_offset_y: offset,
                    column { width: 4, height: 4, flex_shrink: 0, graphic: img }
                }
            }
        }

        let mut sixel_out = Vec::new();
        let sixel_host = Renderer::mount(
            VirtualDom::new_with_props(view, (img.clone(), 2usize)),
            &mut sixel_out,
            Options {
                columns: 20,
                rows: 4,
                interactive: true,
                stdout_is_tty: true,
                graphics: GraphicsProtocol::Sixel,
                ..Options::default()
            },
        )?;
        assert_eq!(sixel_host.frame.graphics.len(), 1);
        assert_eq!(sixel_host.frame.graphics[0].src_y_px, 20);
        assert_eq!(sixel_host.frame.graphics[0].src_h_px, 20);
        sixel_host.unmount()?;
        let sixel_str = String::from_utf8(sixel_out).unwrap();
        assert!(sixel_str.contains("\x1bP0;1;0q\"1;1;20;20"));

        let mut kitty_out = Vec::new();
        let kitty_host = Renderer::mount(
            VirtualDom::new_with_props(view, (img, 0usize)),
            &mut kitty_out,
            Options {
                columns: 20,
                rows: 4,
                interactive: true,
                stdout_is_tty: true,
                graphics: GraphicsProtocol::Kitty,
                ..Options::default()
            },
        )?;
        assert_eq!(kitty_host.frame.graphics[0].src_y_px, 0);
        assert_eq!(kitty_host.frame.graphics[0].src_h_px, 20);
        kitty_host.unmount()?;
        let kitty_str = String::from_utf8(kitty_out).unwrap();
        assert!(kitty_str.contains("\x1b_Ga=T,f=32,s=20,v=20,c=4,r=2,C=1,q=2,"));
        assert!(kitty_str.contains(KITTY_CLEAR_ALL));
        Ok(())
    }

    #[test]
    fn median_cut_preserves_pinned_background_color() {
        let mut rgba = Vec::with_capacity(32 * 18 * 4);
        for y in 0..18u32 {
            for x in 0..32u32 {
                if y < 2 {
                    rgba.extend_from_slice(&[28, 30, 61, 255]);
                } else {
                    rgba.extend_from_slice(&[
                        (x * 8) as u8,
                        (y * 14) as u8,
                        ((x + y) * 5) as u8,
                        255,
                    ]);
                }
            }
        }
        let img = PixelImage::from_rgba(32, 18, rgba).with_background([28, 30, 61]);
        let sixel = encode_sixel(&img, 0, 18);
        // [28, 30, 61] maps to (11, 12, 24) in 0..=100 Sixel RGB percent at pinned slot 0.
        assert!(sixel.contains("#0;2;11;12;24"));
        assert!(!sixel.contains("#255;"));
    }

    #[test]
    fn sixel_scroll_repaints_vacated_rows() -> io::Result<()> {
        let img = PixelImage::from_rgba(16, 20, vec![180u8; 16 * 20 * 4]);

        fn view((img, offset): (PixelImage, usize)) -> Element {
            rsx! {
                column { height: 6, width: 20, overflow_y: "hidden", content_offset_y: offset,
                    column { height: 2, width: 20, flex_shrink: 0 }
                    column { width: 4, height: 2, flex_shrink: 0, graphic: img }
                    column { height: 6, width: 20, flex_shrink: 0 }
                }
            }
        }

        let mut out = Vec::new();
        let mut host = Renderer::mount(
            VirtualDom::new_with_props(view, (img.clone(), 0usize)),
            &mut out,
            Options {
                columns: 20,
                rows: 6,
                interactive: true,
                stdout_is_tty: true,
                incremental: true,
                graphics: GraphicsProtocol::Sixel,
                ..Options::default()
            },
        )?;
        assert_eq!(host.frame.graphics[0].y, 2);

        // Moving the graphic from y=2..4 to y=0..2 leaves rows 2..4 with identical blank text;
        // incremental redraw must still erase and repaint those rows to clear old Sixel pixels.
        host.rerender(view((img, 2usize)).unwrap())?;
        assert_eq!(host.frame.graphics[0].y, 0);
        host.unmount()?;
        let output = String::from_utf8(out).unwrap();
        // Initial render does not emit `\x1b[K`; incremental scroll repaints the vacated rows via `\x1b[K`.
        assert!(output.matches("\x1b[K").count() >= 3);
        assert!(output.matches("\x1bP0;1;0q\"1;1;16;20").count() >= 2);
        Ok(())
    }
}
