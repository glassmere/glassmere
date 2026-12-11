//! The inspector's tab strip in windows that are narrower than its tabs, and
//! the diagnostics list's long titles.

mod support;

use glassmere_core::{Context, MonospaceMeasurer, NodeSnapshot, Role, Style};
use glassmere_devtools::{ExportStatus, Inspector, InspectorModel, Recorder, Tab};
use glassmere_scene::{Primitive, Size};
use support::Shown;

const TARGET: Size = Size::new(400.0, 300.0);

/// What the inspector's labels draw.
fn drawn(context: &Context) -> Vec<String> {
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Text { text, .. } | Primitive::StyledText { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

const TAB_NAMES: [&str; 8] = [
    "Tree",
    "Accessibility",
    "Events",
    "Frames",
    "GPU",
    "Scene (",
    "State (",
    "Diagnostics (",
];

const ALL_TABS: [Tab; 8] = [
    Tab::Tree,
    Tab::Accessibility,
    Tab::Events,
    Tab::Frames,
    Tab::Gpu,
    Tab::Scene,
    Tab::State,
    Tab::Diagnostics,
];

#[test]
fn the_tab_strip_scrolls_rather_than_cut_a_tab_it_cannot_reach() {
    for width in [1200.0, 760.0, 400.0] {
        for (selected, tab) in ALL_TABS.into_iter().enumerate() {
            let model =
                InspectorModel::capture(&Context::new(), "Target", TARGET, &Recorder::new(1));
            let mut shown = Shown::sized(Inspector::showing(tab), model, Size::new(width, 820.0));
            shown.frame();
            let nodes = shown.context.snapshots();
            let tabs: Vec<_> = TAB_NAMES
                .iter()
                .map(|name| {
                    nodes
                        .iter()
                        .find(|node| {
                            matches!(node.semantics.role, Role::Button | Role::Tab)
                                && node.semantics.label.starts_with(name)
                        })
                        .unwrap_or_else(|| panic!("no {name} tab at {width}"))
                })
                .collect();
            let here = format!("{tab:?} at {width}");
            let cut = |tab: &&NodeSnapshot| {
                let (clip, bounds) = (tab.clip, tab.bounds);
                (clip.x - bounds.x).abs() > 0.1 || (clip.width - bounds.width).abs() > 0.1
            };
            assert!(!cut(&tabs[selected]), "the selected tab is cut, {here}");
            let cut = tabs.iter().any(cut);
            let scrolls = nodes.iter().any(|node| {
                ["Show earlier tabs", "Show later tabs"].contains(&node.semantics.label.as_str())
            });
            assert!(
                !cut || scrolls,
                "a tab is cut and the strip has no way on, {here}"
            );
            // A window that has the room shows every tab, and no button.
            assert_eq!(cut || scrolls, width < 1000.0, "{here}");
        }
    }
}

#[test]
fn a_diagnostic_title_wider_than_its_button_ends_with_an_ellipsis_and_is_in_a_tooltip() {
    let mut context = Context::new();
    context.set_diagnostics(true);
    context.run(TARGET, &mut MonospaceMeasurer, |ui| {
        ui.keyed("page", |ui| {
            ui.column(Style::default(), |ui| {
                ui.keyed("a_group_with_a_rather_long_key_in_the_path", |ui| {
                    ui.column(Style::default(), |ui| {
                        ui.keyed("nameless", |ui| ui.button(""));
                    });
                });
            });
        });
    });
    let model = InspectorModel::capture(&context, "Target", TARGET, &Recorder::new(1));
    let mut shown = Shown::sized(
        Inspector::showing(Tab::Diagnostics),
        model,
        Size::new(400.0, 600.0),
    );
    shown.frame();
    let host = &shown.context;
    let entry = host
        .find(&["inspector", "tabs", "$panel", "diagnostics", "entry-0"])
        .expect("the entry");
    let entry = host.node(entry).unwrap();
    assert!(
        entry.semantics.label.contains("nameless"),
        "{}",
        entry.semantics.label
    );
    assert_eq!(
        entry.description.as_deref(),
        Some(entry.semantics.label.as_str())
    );
    let text = drawn(host)
        .into_iter()
        .find(|text| text.contains("a_group_wit"))
        .unwrap_or_else(|| panic!("the title is drawn in {:?}", drawn(host)));
    assert!(text.ends_with('\u{2026}'), "{text}");
}

#[test]
fn the_tab_panel_ends_inside_the_window_for_every_tab() {
    // 400 px wraps the Frames summary onto more lines than 760 does, and a
    // written export adds a line of its own to that tab.
    for (width, height, exported) in [
        (760.0, 820.0, false),
        (760.0, 600.0, false),
        (760.0, 820.0, true),
        (400.0, 820.0, false),
        (400.0, 820.0, true),
    ] {
        for tab in ALL_TABS {
            let mut model =
                InspectorModel::capture(&Context::new(), "Target", TARGET, &Recorder::new(1));
            if exported {
                model.export = Some(ExportStatus::Written("exports/frames.csv".into()));
            }
            let mut shown = Shown::sized(Inspector::showing(tab), model, Size::new(width, height));
            shown.frame();
            let panel = shown
                .context
                .find(&["inspector", "tabs", "$panel"])
                .expect("the panel");
            let bounds = shown.context.node(panel).unwrap().bounds;
            // The page leaves 12 px under it.
            assert!(
                bounds.y + bounds.height <= height - 12.0 + 0.5,
                "{tab:?} at {width}x{height}, exported {exported}: {bounds:?}"
            );
        }
    }
}
