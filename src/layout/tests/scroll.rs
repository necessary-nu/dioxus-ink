use super::*;

#[test]
fn clipped_and_overstruck_wide_glyphs_preserve_style() {
    let mut frame = Frame {
        rows: vec![vec![Cell::default(); 6]],
        ..Default::default()
    };
    let full = Clip {
        left: 0,
        right: 6,
        top: 0,
        bottom: 1,
    };
    let inner = Clip {
        left: 1,
        right: 4,
        top: 0,
        bottom: 1,
    };
    let styled = TextStyle {
        color: Some("cyan".into()),
        background: Some("blue".into()),
        ..Default::default()
    };
    let plain = TextStyle::default();

    frame.put(full, 0, 0, "L", &plain);
    frame.put(full, 4, 0, "R", &plain);
    frame.put(inner, 0, 0, "😀", &styled);
    frame.put(inner, 2, 0, "a", &styled);
    frame.put(inner, 3, 0, "界", &styled);

    assert_eq!(frame.rows[0][0].symbol, "L");
    assert_eq!(frame.rows[0][1].symbol, " ");
    assert_eq!(frame.rows[0][1].style, styled);
    assert_eq!(frame.rows[0][2].symbol, "a");
    assert_eq!(frame.rows[0][3].symbol, " ");
    assert_eq!(frame.rows[0][3].style, styled);
    assert_eq!(frame.rows[0][4].symbol, "R");
    assert_eq!(frame.rows[0][4].style, plain);

    let mut overstrike = Frame {
        rows: vec![vec![Cell::default(); 4]],
        ..Default::default()
    };
    let wide_clip = Clip {
        left: 0,
        right: 4,
        top: 0,
        bottom: 1,
    };
    overstrike.put(wide_clip, 0, 0, "界", &styled);
    overstrike.put(wide_clip, 2, 0, "漢", &styled);
    overstrike.put(wide_clip, 1, 0, "x", &plain);
    overstrike.put(wide_clip, 2, 0, "y", &plain);

    assert_eq!(overstrike.rows[0][0].symbol, " ");
    assert_eq!(overstrike.rows[0][0].style, styled);
    assert_eq!(overstrike.rows[0][1].symbol, "x");
    assert_eq!(overstrike.rows[0][2].symbol, "y");
    assert_eq!(overstrike.rows[0][3].symbol, " ");
    assert_eq!(overstrike.rows[0][3].style, styled);
}

#[test]
fn fractional_and_non_finite_scroll_offsets_normalize() {
    fn app((ox, oy): (f64, f64)) -> Element {
        rsx! {
            row { width: 4, height: 1, overflow: "hidden", content_offset_x: ox, content_offset_y: oy,
                column { flex_shrink: 0, width: 6, text { "abcdef\n012345" } }
            }
        }
    }
    let mut tree = TerminalTree::default();
    VirtualDom::new_with_props(app, (1.9, 1.9)).rebuild(&mut tree);
    assert_eq!(tree.layout(6, 2).plain(), "1234");

    let mut non_finite = TerminalTree::default();
    VirtualDom::new_with_props(app, (f64::NAN, f64::INFINITY)).rebuild(&mut non_finite);
    assert_eq!(non_finite.layout(6, 2).plain(), "abcd");
}
