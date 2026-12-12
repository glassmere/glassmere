//! Pins what the doc comments of `dock.rs` say about the layout model.

use glassmere_core::{
    Axis, DockAction, DockArea, DockFloat, DockLayout, DockNode, DockPlace, DockTabs, DockTarget,
    DockWindow, DockWindowId, DockZone,
};

fn group(layout: &DockLayout, panel: &str) -> Vec<String> {
    layout.group_of(panel).unwrap().to_vec()
}

const EXAMPLE: &str = "dock v1
main {
    split horizontal 0.25 {
        tabs 0 \"files\" \"search\"
        split vertical 0.7 {
            tabs 1 \"editor\" \"preview\"
            tabs 0 \"output\"
        }
    }
}
float 120 80 320 240 { tabs 0 \"inspector\" }
window 1 640 480 { tabs 0 \"console\" }
";

#[test]
fn the_module_example_parses_and_round_trips() {
    let layout = DockLayout::parse(EXAMPLE).unwrap();
    assert_eq!(DockLayout::parse(&layout.to_text()).unwrap(), layout);
    assert_eq!(layout.panels().len(), 7);
    assert_eq!(layout.place_of("inspector"), Some(DockPlace::Float(0)));
    assert_eq!(
        layout.place_of("console"),
        Some(DockPlace::Window(DockWindowId(1)))
    );
}

#[test]
fn zones_put_the_dropped_panel_on_the_named_side() {
    for (zone, axis, dropped_first) in [
        (DockZone::Left, Axis::Horizontal, true),
        (DockZone::Right, Axis::Horizontal, false),
        (DockZone::Top, Axis::Vertical, true),
        (DockZone::Bottom, Axis::Vertical, false),
    ] {
        let mut layout = DockLayout::new(DockNode::row(
            0.5,
            DockNode::tabs(["a"]),
            DockNode::column(0.5, DockNode::tabs(["b"]), DockNode::tabs(["c"])),
        ));
        assert!(layout.move_panel(
            "a",
            DockTarget::Group {
                anchor: "b".into(),
                zone
            }
        ));
        let Some(DockNode::Split { first: rest, .. }) = layout.root else {
            panic!("root is not a split");
        };
        let DockNode::Split {
            axis: got,
            first,
            second,
            fraction,
        } = *rest
        else {
            panic!("not a split");
        };
        assert_eq!((got, fraction), (axis, 0.5));
        let (dropped, anchor) = if dropped_first {
            (first, second)
        } else {
            (second, first)
        };
        assert_eq!(*dropped, DockNode::tabs(["a"]), "{zone:?}");
        assert_eq!(*anchor, DockNode::tabs(["b"]), "{zone:?}");
    }
}

#[test]
fn center_joins_the_tabs_and_a_floating_group_never_splits() {
    let mut layout = DockLayout::parse(EXAMPLE).unwrap();
    assert!(layout.move_panel(
        "output",
        DockTarget::Group {
            anchor: "files".into(),
            zone: DockZone::Center
        }
    ));
    assert_eq!(group(&layout, "files"), ["files", "search", "output"]);
    for zone in [
        DockZone::Left,
        DockZone::Right,
        DockZone::Top,
        DockZone::Bottom,
    ] {
        let mut layout = DockLayout::parse(EXAMPLE).unwrap();
        assert!(layout.move_panel(
            "editor",
            DockTarget::Group {
                anchor: "inspector".into(),
                zone
            }
        ));
        assert_eq!(group(&layout, "inspector"), ["inspector", "editor"]);
        assert_eq!(layout.floating.len(), 1);
    }
}

#[test]
fn new_windows_get_one_more_than_the_largest_id_in_use() {
    let mut layout = DockLayout::parse(EXAMPLE).unwrap();
    layout.windows[0].id = DockWindowId(7);
    let new = DockTarget::Window {
        width: 300.0,
        height: 300.0,
    };
    assert!(layout.move_panel("output", new.clone()));
    assert_eq!(
        layout.place_of("output"),
        Some(DockPlace::Window(DockWindowId(8)))
    );
    // Without windows the first one is 1.
    let mut layout = DockLayout::new(DockNode::tabs(["a", "b"]));
    assert!(layout.move_panel("a", new));
    assert_eq!(
        layout.place_of("a"),
        Some(DockPlace::Window(DockWindowId(1)))
    );
}

#[test]
fn a_new_window_is_one_past_the_largest_id_wherever_that_window_sits_in_the_list() {
    let new = DockTarget::Window {
        width: 300.0,
        height: 300.0,
    };
    // The largest id first, in the middle and last: neither the first nor the
    // last window nor the smallest id gives 10.
    for ids in [[9, 5, 2], [5, 9, 2], [5, 2, 9]] {
        let mut layout = DockLayout::new(DockNode::tabs(["a", "b"]));
        layout.windows = ids
            .map(|id| DockWindow {
                id: DockWindowId(id),
                width: 300.0,
                height: 300.0,
                root: DockNode::tabs([format!("w{id}")]),
            })
            .to_vec();
        assert!(layout.move_panel("a", new.clone()), "{ids:?}");
        assert_eq!(
            layout.place_of("a"),
            Some(DockPlace::Window(DockWindowId(10))),
            "{ids:?}"
        );
    }
}

#[test]
fn closing_a_window_among_several_frees_its_id_only_when_it_was_the_largest() {
    let open = |layout: &mut DockLayout, panel: &str| {
        assert!(layout.move_panel(
            panel,
            DockTarget::Window {
                width: 300.0,
                height: 300.0,
            }
        ));
        let Some(DockPlace::Window(id)) = layout.place_of(panel) else {
            panic!("{panel} is not in a window");
        };
        id.0
    };
    let mut layout = DockLayout::new(DockNode::tabs(["a", "b", "c", "d", "e"]));
    assert_eq!(open(&mut layout, "a"), 1);
    assert_eq!(open(&mut layout, "b"), 2);
    assert_eq!(open(&mut layout, "c"), 3);
    // The middle one goes: the largest is still 3, so the next is 4, not 2.
    assert_eq!(layout.remove_window(DockWindowId(2)), ["b"]);
    assert_eq!(open(&mut layout, "d"), 4);
    // The largest goes: its id is the one the next window gets.
    assert_eq!(layout.remove_window(DockWindowId(4)), ["d"]);
    assert_eq!(open(&mut layout, "e"), 4);
}

#[test]
fn remove_window_gives_back_the_panels_of_its_groups_in_order_and_forgets_the_window() {
    let mut layout = DockLayout::parse(
        "dock v1
main { tabs 0 \"main\" }
window 1 300 300 { tabs 0 \"keep\" }
window 2 640 480 {
    split horizontal 0.5 {
        tabs 0 \"one\" \"two\"
        split vertical 0.5 {
            tabs 0 \"three\"
            tabs 0 \"four\"
        }
    }
}
",
    )
    .unwrap();
    assert_eq!(
        layout.remove_window(DockWindowId(2)),
        ["one", "two", "three", "four"]
    );
    assert_eq!(layout.windows.len(), 1);
    assert_eq!(layout.windows[0].id, DockWindowId(1));
    assert_eq!(layout.place_of("one"), None);
    assert_eq!(layout.panels(), ["main", "keep"]);

    // An id the layout does not have leaves it as it was.
    let before = layout.clone();
    assert!(layout.remove_window(DockWindowId(2)).is_empty());
    assert!(layout.remove_window(DockWindowId(99)).is_empty());
    assert_eq!(layout, before);
}

#[test]
fn tab_positions_count_the_strip_with_the_dragged_tab_in_it() {
    let tabs = || DockLayout::new(DockNode::tabs(["a", "b", "c"]));
    for (panel, index, expected) in [
        ("a", 0, ["a", "b", "c"]),
        ("a", 2, ["b", "a", "c"]),
        ("a", 3, ["b", "c", "a"]),
        ("a", 99, ["b", "c", "a"]),
        ("c", 0, ["c", "a", "b"]),
        ("c", 1, ["a", "c", "b"]),
        ("b", 3, ["a", "c", "b"]),
    ] {
        let mut layout = tabs();
        layout.move_panel(
            panel,
            DockTarget::Tab {
                anchor: "a".into(),
                index,
            },
        );
        assert_eq!(group(&layout, "a"), expected, "{panel} to {index}");
    }
    // From another group the index is a position in the target strip.
    let mut layout = DockLayout::new(DockNode::row(
        0.5,
        DockNode::tabs(["a", "b"]),
        DockNode::tabs(["x"]),
    ));
    assert!(layout.move_panel(
        "x",
        DockTarget::Tab {
            anchor: "a".into(),
            index: 1
        }
    ));
    assert_eq!(group(&layout, "a"), ["a", "x", "b"]);
    assert_eq!(
        layout.root,
        Some(DockNode::Tabs(DockTabs {
            panels: vec!["a".into(), "x".into(), "b".into()],
            active: 1
        }))
    );
}

#[test]
fn an_edge_gives_the_new_panel_a_quarter_and_center_adds_a_last_tab() {
    for (zone, first_is_new, fraction) in [
        (DockZone::Left, true, 0.25),
        (DockZone::Top, true, 0.25),
        (DockZone::Right, false, 0.75),
        (DockZone::Bottom, false, 0.75),
    ] {
        let mut layout = DockLayout::new(DockNode::row(
            0.5,
            DockNode::tabs(["a"]),
            DockNode::tabs(["b", "c"]),
        ));
        assert!(layout.move_panel(
            "c",
            DockTarget::Edge {
                area: DockArea::Main,
                zone
            }
        ));
        let Some(DockNode::Split {
            fraction: got,
            first,
            second,
            ..
        }) = &layout.root
        else {
            panic!("not a split");
        };
        assert_eq!(*got, fraction, "{zone:?}");
        let new = if first_is_new { first } else { second };
        assert_eq!(**new, DockNode::tabs(["c"]), "{zone:?}");
    }
    let mut layout = DockLayout::new(DockNode::row(
        0.5,
        DockNode::tabs(["a", "b"]),
        DockNode::tabs(["c"]),
    ));
    assert!(layout.move_panel(
        "c",
        DockTarget::Edge {
            area: DockArea::Main,
            zone: DockZone::Center
        }
    ));
    let Some(DockNode::Tabs(tabs)) = &layout.root else {
        panic!()
    };
    assert_eq!(
        (tabs.panels.clone(), tabs.active),
        (["a", "b", "c"].map(String::from).to_vec(), 2)
    );
    // A main area with no tree becomes the panel, whatever the zone.
    let mut layout = DockLayout::default();
    layout.floating.push(DockFloat {
        x: 0.0,
        y: 0.0,
        width: 300.0,
        height: 300.0,
        tabs: DockTabs {
            panels: vec!["f".into(), "g".into()],
            active: 0,
        },
    });
    assert!(layout.move_panel(
        "g",
        DockTarget::Edge {
            area: DockArea::Main,
            zone: DockZone::Left
        }
    ));
    assert_eq!(layout.root, Some(DockNode::tabs(["g"])));
}

#[test]
fn normalize_repairs_what_the_docs_say() {
    let mut layout = DockLayout {
        root: Some(DockNode::Split {
            axis: Axis::Horizontal,
            fraction: 7.0,
            first: Box::new(DockNode::Tabs(DockTabs {
                panels: vec!["a".into(), "b".into()],
                active: 9,
            })),
            second: Box::new(DockNode::Split {
                axis: Axis::Vertical,
                fraction: f32::NAN,
                first: Box::new(DockNode::tabs(["c"])),
                second: Box::new(DockNode::tabs(["d"])),
            }),
        }),
        floating: vec![DockFloat {
            x: f32::NAN,
            y: f32::INFINITY,
            width: 5.0,
            height: f32::NAN,
            tabs: DockTabs {
                panels: vec!["e".into()],
                active: 4,
            },
        }],
        windows: vec![
            DockWindow {
                id: DockWindowId(2),
                width: 1.0,
                height: f32::NAN,
                root: DockNode::tabs(["f"]),
            },
            DockWindow {
                id: DockWindowId(2),
                width: 500.0,
                height: 500.0,
                root: DockNode::tabs(["g"]),
            },
        ],
    };
    layout.normalize();
    let Some(DockNode::Split {
        fraction,
        first,
        second,
        ..
    }) = &layout.root
    else {
        panic!()
    };
    assert_eq!(*fraction, 0.95);
    assert_eq!(
        **first,
        DockNode::Tabs(DockTabs {
            panels: vec!["a".into(), "b".into()],
            active: 1
        })
    );
    let DockNode::Split { fraction, .. } = &**second else {
        panic!()
    };
    assert_eq!(*fraction, 0.5);
    let float = &layout.floating[0];
    assert_eq!(
        (float.x, float.y, float.width, float.height),
        (0.0, 0.0, 160.0, 240.0)
    );
    assert_eq!(float.tabs.active, 0);
    assert_eq!(layout.windows.len(), 1);
    assert_eq!(
        (layout.windows[0].width, layout.windows[0].height),
        (200.0, 480.0)
    );
    layout.floating[0].height = 10.0;
    layout.windows[0].height = 10.0;
    layout.normalize();
    assert_eq!(layout.floating[0].height, 100.0);
    assert_eq!(layout.windows[0].height, 150.0);
    let mut low = DockNode::row(0.0, DockNode::tabs(["a"]), DockNode::tabs(["b"]));
    if let DockNode::Split { fraction, .. } = &mut low {
        *fraction = -3.0;
    }
    let mut layout = DockLayout::new(low);
    layout.normalize();
    let Some(DockNode::Split { fraction, .. }) = layout.root else {
        panic!()
    };
    assert_eq!(fraction, 0.05);
}

#[test]
fn apply_reports_no_change_for_a_float_that_was_already_in_front_with_that_rectangle() {
    let mut layout = DockLayout::parse(EXAMPLE).unwrap();
    let before = layout.clone();
    assert!(!layout.apply(DockAction::Raise("inspector".into())));
    assert_eq!(layout, before);
    assert!(!layout.apply(DockAction::FloatRect {
        float: "inspector".into(),
        x: 120.0,
        y: 80.0,
        width: 320.0,
        height: 240.0,
    }));
    assert_eq!(layout, before);
    assert!(layout.apply(DockAction::FloatRect {
        float: "inspector".into(),
        x: 121.0,
        y: 80.0,
        width: 320.0,
        height: 240.0,
    }));
    // An unknown float, or a select of what is selected, is no change.
    assert!(!layout.apply(DockAction::Raise("ghost".into())));
    assert!(!layout.apply(DockAction::Select("files".into())));
    assert!(layout.apply(DockAction::Select("search".into())));
}

#[test]
fn closing_drops_empty_containers_and_show_brings_the_panel_back_into_the_main_tree() {
    let mut layout = DockLayout::parse(EXAMPLE).unwrap();
    assert!(layout.close("console"));
    assert!(layout.windows.is_empty());
    assert!(layout.close("inspector"));
    assert!(layout.floating.is_empty());
    assert!(!layout.close("inspector"));
    assert!(layout.close("output"));
    // The split that held it collapsed to its other side.
    let Some(DockNode::Split { second, .. }) = &layout.root else {
        panic!()
    };
    assert_eq!(
        **second,
        DockNode::tabs(["editor", "preview"]).with_active(1)
    );
    layout.show("inspector");
    assert_eq!(
        group(&layout, "inspector"),
        ["files", "search", "inspector"]
    );
    assert_eq!(layout.place_of("inspector"), Some(DockPlace::Main));
}

trait WithActive {
    fn with_active(self, active: usize) -> Self;
}
impl WithActive for DockNode {
    fn with_active(mut self, active: usize) -> Self {
        if let DockNode::Tabs(tabs) = &mut self {
            tabs.active = active;
        }
        self
    }
}

#[test]
fn text_round_trips_for_normalized_layouts_only() {
    let mut layout = DockLayout::parse(EXAMPLE).unwrap();
    layout.show("a \"q\" \\ id");
    assert_eq!(DockLayout::parse(&layout.to_text()).unwrap(), layout);
    // An id with a line break does not survive.
    layout.show("two\nlines");
    assert!(DockLayout::parse(&layout.to_text()).is_err());
    // An unnormalized layout is repaired by the parse, so it comes back different.
    let unnormalized = DockLayout::new(DockNode::tabs(Vec::<String>::new()));
    assert_ne!(
        DockLayout::parse(&unnormalized.to_text()).unwrap(),
        unnormalized
    );
}

#[test]
fn parse_needs_no_main_block_and_reports_lexical_errors_before_syntax_errors() {
    assert_eq!(DockLayout::parse("dock v1").unwrap(), DockLayout::default());
    assert!(DockLayout::parse("float 1 2 300 300 { tabs 0 \"a\" }\ndock v1").is_err());
    // Blocks come in any order.
    let layout = DockLayout::parse(
        "dock v1\nwindow 3 300 300 { tabs 0 \"w\" }\nfloat 1 2 300 300 { tabs 0 \"f\" }\nmain { tabs 0 \"m\" }",
    )
    .unwrap();
    assert_eq!(layout.panels(), ["m", "f", "w"]);
    // A syntax problem on line 1 and a lexical one on line 3: line 3 is reported.
    let error = DockLayout::parse("dock v2\nmain {\n  /\n}").unwrap_err();
    assert_eq!(
        (error.line, error.message.as_str()),
        (3, "a comment starts with `//`")
    );
    // Input that ends too early names the last line of the text.
    let error = DockLayout::parse("dock v1\nmain {\n\n\n").unwrap_err();
    assert_eq!(error.line, 4);
    let error = DockLayout::parse("dock v1\nmain {\n").unwrap_err();
    assert_eq!(error.line, 2);
    let error = DockLayout::parse("").unwrap_err();
    assert_eq!(error.line, 1);
    let error = DockLayout::parse("dock v1\nmain { }\nfloat 1 2 3 4 {\n tabs 0 \"a\"\n\n// end\n")
        .unwrap_err();
    assert_eq!(error.line, 6);
}
