use super::*;

// [spec:dtui:req:ink.layout.position/test]
#[test]
fn absolute_descendants_skip_static_ancestors() -> Result<(), String> {
    struct Placement {
        size: usize,
        marker: Metrics,
        cells: String,
    }
    fn render(size: usize) -> Placement {
        fn app() -> Element {
            rsx! {
                row { margin_left: 2, margin_top: 1, height: 4,
                    row { position: "static", margin_left: 3, top: 2,
                        row { position: "static", margin_left: 1,
                            row { position: "absolute", left: 1, top: 1, text { "+" } }
                        }
                    }
                }
            }
        }
        let tree = mount(app);
        let frame = tree.layout(size, 6);
        let mut id = tree.roots()[0];
        for _ in 0..3 {
            id = tree[id].children[0];
        }
        Placement {
            size,
            marker: frame.measure(id).unwrap(),
            cells: frame.plain(),
        }
    }
    fn check(
        Placement {
            size,
            marker,
            cells,
        }: Placement,
    ) -> Result<(), String> {
        if (marker.x, marker.y) != (3, 2) || cells != "\n\n   +\n\n" {
            return Err(format!("at width {size} got {marker:?} {cells:?}"));
        }
        Ok(())
    }
    check(render(12))?;
    check(render(20))
}

#[test]
fn offsets_use_the_nearest_positioned_box() {
    fn app() -> Element {
        rsx! {
            row { height: 5, border_style: "single",
                row { position: "relative", left: 1, top: 1, text { "B" } }
                text { "Z" }
                row { position: "absolute", bottom: 0, right: 1, text { "C" } }
            }
        }
    }
    let tree = mount(app);
    let frame = tree.layout(8, 5);
    let root = &tree[tree.roots()[0]];
    assert_eq!(
        frame.plain(),
        "┌──────┐\n│ Z    │\n│ B    │\n│    C │\n└──────┘"
    );
    let bounds = frame.measure(root.children[0]).unwrap();
    assert_eq!((bounds.x, bounds.y), (2, 2));
}
