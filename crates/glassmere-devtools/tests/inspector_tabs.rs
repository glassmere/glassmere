//! The inspector's tab strip in windows that are narrower than its tabs, and
//! the diagnostics list's long titles.

mod support;

use glassmere_core::{
    Action, Context, GridMsg, ItemId, Length, MIN_TEXT_CONTRAST, MonospaceMeasurer, NodeSnapshot,
    Role, Store, Style, Theme,
};
use glassmere_devtools::{
    ExportStatus, GpuSnapshot, Inspector, InspectorModel, InspectorMsg, Recorder, Tab,
};
use glassmere_scene::{Point, Primitive, Size};
use std::time::Duration;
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

/// A model with something on every tab: nodes, a layer, a store with a value
/// derived from another, events, frames, a GPU report and a diagnostic.
fn full_model() -> InspectorModel {
    let store = Store::new();
    let celsius = store.signal("celsius", 20i32);
    let read = celsius.clone();
    let fahrenheit = store.memo("fahrenheit", move || read.get() * 9 / 5 + 32);
    let mut context = Context::new();
    context.set_diagnostics(true);
    let mut recorder = Recorder::new(16);
    for frame in 0..4 {
        celsius.set(20 + frame);
        let stats = context.run(TARGET, &mut MonospaceMeasurer, |ui| {
            ui.observe(&store);
            ui.keyed("page", |ui| {
                ui.column(Style::default(), |ui| {
                    ui.keyed("reading", |ui| ui.label(format!("{}", fahrenheit.get())));
                    ui.keyed("faded", |ui| {
                        ui.container(
                            Style::default()
                                .width(Length::Px(120.0))
                                .height(Length::Px(40.0))
                                .opacity(0.5),
                            |ui| {
                                ui.keyed("inside", |ui| ui.label("Faded"));
                            },
                        );
                    });
                    ui.keyed("nameless", |ui| ui.button(""));
                });
            });
        });
        recorder.frame(
            stats,
            Duration::from_micros(500),
            Duration::from_micros(900),
        );
        recorder.event(1, format!("Event {frame}"), frame % 2 == 0);
        recorder.gpu(
            GpuSnapshot {
                adapter: "Test adapter (Dx12)".into(),
                timestamps: true,
                passes: vec![("main".into(), Duration::from_micros(1500)); 40],
                draw_calls: 12,
                quads: 340,
                text_batches: 3,
                render_passes: 2,
                memory: vec![("Buffers".into(), 1 << 20), ("Layers".into(), 3 << 20)],
                memory_peak: 8 << 20,
                driver: Some((64 << 20, 96 << 20)),
                ..GpuSnapshot::default()
            },
            None,
        );
    }
    InspectorModel::capture(&context, "Target", TARGET, &recorder)
}

#[test]
fn the_tab_panel_ends_inside_the_window_for_every_tab() {
    // 400 px wraps the Frames summary onto more lines than 760 does, and a
    // written export adds a line of its own to that tab.
    // Style warnings stand above the tabs.
    for (width, height, exported, warnings) in [
        (760.0, 820.0, false, 0),
        (760.0, 600.0, false, 0),
        (760.0, 820.0, true, 0),
        (400.0, 820.0, false, 0),
        (400.0, 820.0, true, 0),
        (760.0, 820.0, false, 1),
        (400.0, 820.0, true, 40),
        (400.0, 440.0, false, 40),
    ] {
        for tab in ALL_TABS {
            let mut model = full_model();
            model.warnings = vec!["unknown class: titel".into(); warnings];
            assert!(!model.state.is_empty() && !model.layers.is_empty());
            assert!(!model.diagnostics.is_empty() && model.gpu.is_some());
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
                "{tab:?} at {width}x{height}, exported {exported}, {warnings} warnings: {bounds:?}"
            );
            if tab == Tab::Scene {
                // The layers take what the memory lines leave, not nothing.
                let layers = shown
                    .context
                    .find(&["inspector", "tabs", "$panel", "scene", "layers"])
                    .expect("the layers");
                let room = shown.context.node(layers).unwrap().bounds.height;
                assert!(room >= 60.0, "{width}x{height}: {room}");
            }
        }
    }
}

/// The first text of the scene that is harder to read than it should be on the
/// fill that is under it.
fn unreadable(context: &Context) -> Option<String> {
    let primitives = &context.scene().primitives;
    primitives
        .iter()
        .enumerate()
        .find_map(|(index, primitive)| {
            let (Primitive::Text {
                rect, text, color, ..
            }
            | Primitive::StyledText {
                rect, text, color, ..
            }) = primitive
            else {
                return None;
            };
            let at = Point {
                x: rect.x + 1.0,
                y: rect.y + rect.height / 2.0,
            };
            let fill = |primitive: &Primitive| match primitive {
                Primitive::Quad { rect, color, .. } if rect.contains(at) && color.3 == 255 => {
                    Some(*color)
                }
                _ => None,
            };
            let under = primitives[..index].iter().rev().find_map(fill);
            let ratio = color.contrast_ratio(under.unwrap_or(context.theme().window));
            (ratio < MIN_TEXT_CONTRAST).then(|| format!("{text:?} is {ratio:.2} : 1"))
        })
}

/// The window has the system's theme, which may be a light or a high-contrast one.
#[test]
fn every_text_is_readable_in_every_theme() {
    let mut model = full_model();
    model.warnings = vec!["unknown class: titel".into()];
    let nodes = model.nodes();
    let changed = nodes.iter().find(|node| !node.details.changed.is_empty());
    let changed = ItemId(changed.expect("a changed node").snapshot.id.0);
    let ignored = model.events.iter().find(|event| !event.handled);
    let ignored = ItemId(ignored.expect("an event nothing took").sequence);
    for theme in [
        Theme::dark(),
        Theme::light(),
        Theme::high_contrast(),
        Theme::high_contrast_light(),
    ] {
        for (tab, select) in ALL_TABS
            .into_iter()
            .flat_map(|tab| [(tab, false), (tab, true)])
        {
            let mut shown = Shown::new(Inspector::showing(tab), model.clone());
            if select {
                for select in [
                    InspectorMsg::Tree(GridMsg::Select(changed)),
                    InspectorMsg::Events(GridMsg::Select(ignored)),
                ] {
                    shown.host.inspector.update(select, &model);
                }
            }
            shown.context.set_theme(theme.clone());
            shown.frame();
            assert_eq!(
                unreadable(&shown.context),
                None,
                "{tab:?} in {}, with a row selected: {select}",
                theme.name
            );
        }
    }
}

/// A text is listed whole in a node's details, and a frame has a pass for each
/// layer, so both may be longer than the window.
#[test]
fn the_end_of_long_details_and_of_many_gpu_passes_can_be_reached() {
    let labelled = |context: &Context, label: &str| {
        let mut nodes = context.snapshots().into_iter();
        nodes
            .find(|node| node.semantics.label.starts_with(label))
            .unwrap_or_else(|| panic!("no {label}"))
    };
    let mut context = Context::new();
    let text = "A paragraph that says a little more than a caption would. ".repeat(20);
    context.run(TARGET, &mut MonospaceMeasurer, |ui| {
        ui.button(text.as_str());
    });
    let model = InspectorModel::capture(&context, "Target", TARGET, &Recorder::new(1));
    let button = labelled(&context, &text).id;
    for size in [Size::new(760.0, 820.0), Size::new(400.0, 500.0)] {
        let mut details = Inspector::default();
        details.update(InspectorMsg::ShowNode(button), &model);
        let passes = Inspector::showing(Tab::Gpu);
        for (inspector, model, last) in [
            (details, model.clone(), "Focus in inspected window"),
            (passes, full_model(), "The driver's allocator reports"),
        ] {
            let mut shown = Shown::sized(inspector, model, size);
            shown.frame();
            let id = labelled(&shown.context, last).id;
            shown.context.action(id, Action::ScrollIntoView);
            shown.frame();
            let line = labelled(&shown.context, last);
            assert!(
                line.clip.height > line.bounds.height - 0.1,
                "{last} in {size:?}: {:?} of {:?} shows",
                line.clip,
                line.bounds
            );
        }
    }
}
