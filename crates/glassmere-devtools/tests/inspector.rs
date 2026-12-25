mod support;

use glassmere_core::{
    Action, Context, Dirty, Event, Key, Length, Modifiers, MonospaceMeasurer, Role, Store, Style,
};
use glassmere_devtools::{ExportStatus, Inspector, InspectorModel, InspectorMsg, Recorder, Tab};
use glassmere_scene::{Color, Primitive, Size, TextMeasurer, TextStyle};
use std::time::Duration;
use support::Shown;

const TARGET: Size = Size::new(400.0, 300.0);

fn declare(context: &mut Context, recorder: &mut Recorder, title: &str) {
    let stats = context.run(TARGET, &mut MonospaceMeasurer, |ui| {
        ui.keyed("page", |ui| {
            ui.column(Style::default(), |ui| {
                ui.keyed("title", |ui| ui.label(title));
                ui.keyed("save", |ui| ui.button("Save"));
            });
        });
    });
    recorder.frame(
        stats,
        Duration::from_micros(500),
        Duration::from_micros(900),
    );
}

fn key(context: &mut Context, key: Key) {
    context.event(Event::KeyDown {
        key,
        modifiers: Modifiers::default(),
        repeat: false,
    });
}

#[test]
fn model_captures_paths_depths_last_changes_and_history() {
    let mut context = Context::new();
    let mut recorder = Recorder::new(8);
    declare(&mut context, &mut recorder, "Hello");
    recorder.event(1, "PointerMoved".into(), true);
    declare(&mut context, &mut recorder, "Hello!");
    let model = InspectorModel::capture(&context, "Target", TARGET, &recorder);
    assert_eq!(model.nodes().len(), 4);
    let save = context.find(&["page", "save"]).unwrap();
    let title = context.find(&["page", "title"]).unwrap();
    assert_eq!(model.path(save), "page/save");
    assert_eq!(model.node(save).unwrap().depth, 2);
    let changed = &model.node(title).unwrap().details;
    assert!(changed.changed.contains(Dirty::TEXT) && changed.painted);
    assert!(model.node(save).unwrap().details.changed.is_empty());
    assert_eq!(model.node(save).unwrap().details.key, "save");
    assert_eq!((model.frames.len(), model.events.len()), (2, 1));
    assert_eq!(recorder.csv().lines().count(), 3);
    assert!(recorder.csv().starts_with("frame,declare_us"));
}

#[test]
fn inspector_rows_follow_collapse_selection_drives_overlay_and_export_is_requested() {
    let mut context = Context::new();
    let mut recorder = Recorder::new(8);
    declare(&mut context, &mut recorder, "Hello");
    let model = InspectorModel::capture(&context, "Target", TARGET, &recorder);
    let mut shown = Shown::new(Inspector::default(), model);
    shown.frame();
    let tree = shown
        .context
        .find(&["inspector", "tabs", "$panel", "body", "tree"])
        .unwrap();
    let rows = |shown: &Shown| shown.context.node(tree).unwrap().collection.unwrap().total;
    assert_eq!(rows(&shown), 4);
    assert!(shown.host.inspector.overlay(&shown.host.model).is_empty());
    shown.context.action(tree, Action::Focus);
    key(&mut shown.context, Key::End);
    shown.frame();
    let save = context.find(&["page", "save"]).unwrap();
    assert_eq!(shown.host.inspector.selected(), Some(save));
    let overlay = shown.host.inspector.overlay(&shown.host.model);
    assert_eq!(overlay.len(), 4, "selection outline is four edge quads");
    shown.host.inspector.show_repaints = true;
    assert!(shown.host.inspector.overlay(&shown.host.model).len() > 4);
    key(&mut shown.context, Key::Home);
    key(&mut shown.context, Key::ArrowLeft);
    shown.frame();
    assert_eq!(rows(&shown), 1, "collapsing the root hides its subtree");
    key(&mut shown.context, Key::ArrowRight);
    shown.frame();
    assert_eq!(rows(&shown), 4);
    shown.host.inspector.tab = Tab::Frames;
    shown.frame();
    let export = shown
        .context
        .find(&[
            "inspector",
            "tabs",
            "$panel",
            "frames-tab",
            "actions",
            "export",
        ])
        .unwrap();
    assert!(shown.context.action(export, Action::Activate));
    assert!(shown.frame().export_csv);
    assert!(!shown.frame().export_csv);
    shown.host.inspector.tab = Tab::Accessibility;
    shown.frame();
    assert!(
        shown.context.node(tree).is_none(),
        "switching tabs recreates the tree"
    );
    let tree = shown
        .context
        .find(&["inspector", "tabs", "$panel", "body", "tree"])
        .unwrap();
    assert_eq!(
        shown.context.node(tree).unwrap().collection.unwrap().total,
        4
    );
}

#[test]
fn the_damage_checkbox_turns_the_overlay_of_the_last_declarations_damage_on_and_off() {
    let mut context = Context::new();
    let mut recorder = Recorder::new(8);
    declare(&mut context, &mut recorder, "Hello");
    declare(&mut context, &mut recorder, "Hello!");
    let model = InspectorModel::capture(&context, "Target", TARGET, &recorder);
    assert!(!model.damage.is_empty(), "the title changed");
    let damage = model.damage.clone();
    let mut shown = Shown::new(Inspector::default(), model);
    shown.frame();
    assert!(!shown.host.inspector.show_damage);
    assert!(shown.host.inspector.overlay(&shown.host.model).is_empty());

    let checkbox = shown
        .context
        .find(&["inspector", "tabs", "$panel", "overlays", "damage"])
        .expect("the Damage checkbox");
    assert!(shown.context.action(checkbox, Action::Activate));
    shown.frame();
    assert!(shown.host.inspector.show_damage);
    // Each region is a translucent fill with a one pixel outline, all red.
    let overlay = shown.host.inspector.overlay(&shown.host.model);
    assert_eq!(overlay.len(), damage.len() * 5);
    for (region, drawn) in damage.iter().zip(overlay.chunks(5)) {
        let Primitive::Quad { rect, color, .. } = &drawn[0] else {
            panic!("a fill first: {drawn:?}");
        };
        assert_eq!((rect, *color), (region, Color(255, 80, 80, 60)));
        assert!(
            drawn[1..].iter().all(|edge| matches!(
                edge,
                Primitive::Quad { color, .. } if *color == Color(255, 80, 80, 220)
            )),
            "{drawn:?}"
        );
    }

    assert!(shown.context.action(checkbox, Action::Activate));
    shown.frame();
    assert!(shown.host.inspector.overlay(&shown.host.model).is_empty());
}

#[test]
fn the_diagnostics_tab_lists_entries_and_selecting_one_shows_its_node_in_the_tree() {
    let mut context = Context::new();
    context.set_diagnostics(true);
    let recorder = Recorder::new(8);
    context.run(TARGET, &mut MonospaceMeasurer, |ui| {
        ui.keyed("page", |ui| {
            ui.column(Style::default(), |ui| {
                ui.keyed("nameless", |ui| ui.button(""));
            });
        });
    });
    let model = InspectorModel::capture(&context, "Target", TARGET, &recorder);
    assert_eq!(model.diagnostics.len(), 1);
    assert_eq!(model.diagnostics[0].path, "page/nameless");

    let mut shown = Shown::new(Inspector::showing(Tab::Diagnostics), model);
    shown.frame();
    let entry = shown
        .context
        .find(&["inspector", "tabs", "$panel", "diagnostics", "entry-0"])
        .expect("the entry is a button");
    assert!(shown.context.action(entry, Action::Activate));
    shown.frame();
    assert_eq!(shown.host.inspector.tab, Tab::Tree);
    assert_eq!(
        shown.host.inspector.selected(),
        context.find(&["page", "nameless"])
    );
    // The node is outlined in the inspected window, where the problem is.
    let nameless = context.find(&["page", "nameless"]).unwrap();
    let bounds = shown.host.model.node(nameless).unwrap().snapshot.bounds;
    let overlay = shown.host.inspector.overlay(&shown.host.model);
    assert!(
        overlay.iter().any(|primitive| matches!(
            primitive,
            glassmere_scene::Primitive::Quad { rect, .. }
                if rect.x >= bounds.x - 2.0 && rect.y >= bounds.y - 2.0
                    && rect.x + rect.width <= bounds.x + bounds.width + 2.0
                    && rect.y + rect.height <= bounds.y + bounds.height + 2.0
        )),
        "no outline of {bounds:?} in {overlay:?}"
    );
    // The inspector's own UI raises no diagnostics.
    assert!(
        shown.context.diagnostics().is_empty(),
        "{:?}",
        shown.context.diagnostics()
    );
}

/// A node shown from a diagnostic is in a row that is there: the nodes above it
/// that were collapsed are opened.
#[test]
fn showing_a_node_opens_the_collapsed_nodes_above_it() {
    let mut context = Context::new();
    let mut recorder = Recorder::new(8);
    declare(&mut context, &mut recorder, "Hello");
    let model = InspectorModel::capture(&context, "Target", TARGET, &recorder);
    let mut shown = Shown::new(Inspector::default(), model);
    shown.frame();
    let tree = shown
        .context
        .find(&["inspector", "tabs", "$panel", "body", "tree"])
        .unwrap();
    let rows = |shown: &Shown| shown.context.node(tree).unwrap().collection.unwrap().total;
    shown.context.action(tree, Action::Focus);
    key(&mut shown.context, Key::Home);
    key(&mut shown.context, Key::ArrowLeft);
    shown.frame();
    assert_eq!(rows(&shown), 1, "collapsing the root hides its subtree");

    let save = context.find(&["page", "save"]).unwrap();
    shown
        .host
        .inspector
        .update(InspectorMsg::ShowNode(save), &shown.host.model);
    shown.frame();
    assert_eq!(rows(&shown), 4, "the root is open again");
    assert_eq!(shown.host.inspector.selected(), Some(save));
}

#[test]
fn the_state_tab_lists_a_stores_values_their_edges_and_what_moved_last() {
    let store = Store::new();
    let celsius = store.signal("celsius", 20i32);
    let read = celsius.clone();
    let fahrenheit = store.memo("fahrenheit", move || read.get() * 9 / 5 + 32);
    // Never set again, so it is not what moved last.
    let _unit = store.signal("unit", 0i32);
    let mut context = Context::new();
    let declare = |context: &mut Context| {
        context.run(TARGET, &mut MonospaceMeasurer, |ui| {
            ui.observe(&store);
            ui.keyed("reading", |ui| ui.label(format!("{}", fahrenheit.get())));
        });
    };
    declare(&mut context);
    celsius.set(100);
    declare(&mut context);

    let model = InspectorModel::capture(&context, "Target", TARGET, &recorderless());
    assert_eq!(model.state.len(), 3);
    let mut shown = Shown::new(Inspector::showing(Tab::State), model);
    shown.frame();
    let host = &shown.context;
    let row = |index: usize| {
        let id = host
            .find(&[
                "inspector",
                "tabs",
                "$panel",
                "state",
                &format!("state-{index}"),
            ])
            .expect("a row for every value");
        host.details(id).expect("the row")
    };
    assert_eq!(row(0).text, "signal  celsius     v1");
    assert_eq!(row(1).text, "memo    fahrenheit  v2  <- celsius");
    assert_eq!(row(2).text, "signal  unit        v0");
    // What moved last, the signal and the memo that follows it, is picked out
    // in the accent colour; what did not move is muted.
    let theme = host.theme();
    assert_eq!(row(0).style.foreground, Some(theme.accent));
    assert_eq!(row(1).style.foreground, Some(theme.accent));
    assert_eq!(row(2).style.foreground, Some(theme.text_muted));
    assert!(host.diagnostics().is_empty(), "{:?}", host.diagnostics());
}

/// The state tab needs no frame history.
fn recorderless() -> Recorder {
    Recorder::new(1)
}

#[test]
fn the_scene_tab_counts_what_is_held_and_lists_the_layers() {
    let mut context = Context::new();
    context.run(TARGET, &mut MonospaceMeasurer, |ui| {
        ui.keyed("page", |ui| {
            ui.column(Style::default(), |ui| {
                ui.keyed("title", |ui| ui.label("Hello"));
                // An opacity makes a layer, which is what the tab is for.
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
            });
        });
    });
    let model = InspectorModel::capture(&context, "Target", TARGET, &Recorder::new(1));
    assert!(model.memory.nodes >= 5, "{:?}", model.memory);
    assert!(model.memory.scene_primitives > 0);
    assert!(model.memory.text_bytes > 0);
    assert_eq!(model.layers.len(), 1);
    assert_eq!(model.layers[0].opacity, 0.5);
    assert!(model.layers[0].primitives > 0);

    let nodes_in_model = model.memory.nodes;
    let mut shown = Shown::new(Inspector::showing(Tab::Scene), model);
    shown.frame();
    let host = &shown.context;
    let nodes = host
        .find(&["inspector", "tabs", "$panel", "scene", "memory-0"])
        .and_then(|id| host.details(id))
        .expect("the first memory line");
    assert!(
        nodes.text.contains(&format!("{nodes_in_model} nodes")),
        "{}",
        nodes.text
    );
    // Divided by 1024, as every other tab says it.
    assert!(nodes.text.contains(" KiB flat"), "{}", nodes.text);
    let layer = host
        .find(&["inspector", "tabs", "$panel", "scene", "layers", "layer-0"])
        .and_then(|id| host.details(id))
        .expect("the layer row");
    assert!(layer.text.contains("opacity 0.50"), "{}", layer.text);
    assert!(host.diagnostics().is_empty(), "{:?}", host.diagnostics());
}

#[test]
fn the_events_tab_follows_the_newest_event_in_its_own_row_style() {
    let mut context = Context::new();
    let mut recorder = Recorder::new(200);
    declare(&mut context, &mut recorder, "Hello");
    for number in 0..150 {
        recorder.event(1, format!("Event {number}"), number % 2 == 0);
    }
    let model = InspectorModel::capture(&context, "Target", TARGET, &recorder);
    let newest = model.events.last().unwrap().sequence;
    let mut shown = Shown::new(Inspector::showing(Tab::Events), model);
    // The list is revealed once its node exists, which is the second frame.
    shown.frame();
    shown.frame();
    let row = shown
        .context
        .find(&[
            "inspector",
            "tabs",
            "$panel",
            "events",
            &format!("item-{newest}"),
            "label",
        ])
        .expect("the newest event is in view");
    let newest_row = shown.context.details(row).unwrap();
    let text = newest_row.text;
    assert!(text.contains("Event 149"), "{text}");
    // Event 149 went unhandled: a hollow marker, in the muted shade. The one
    // before it was handled: a solid marker, in the text's own colour.
    assert!(text.contains("\u{25cb}"), "{text}");
    let muted = shown.context.theme().text_muted;
    assert_eq!(newest_row.style.foreground, Some(muted));
    let before = shown
        .context
        .find(&[
            "inspector",
            "tabs",
            "$panel",
            "events",
            &format!("item-{}", newest - 1),
            "label",
        ])
        .expect("the one before is in view");
    let before = shown.context.details(before).unwrap();
    assert!(
        before.text.contains("\u{25cf} Event 148"),
        "{}",
        before.text
    );
    assert_eq!(before.style.foreground, None);
    assert!(
        shown
            .context
            .find(&["inspector", "tabs", "$panel", "events", "item-0"])
            .is_none(),
        "the oldest is scrolled away"
    );
}

/// What the Frames tab says of the last CSV export: where it was written, or
/// that it failed and why, which `glassmere-winit` reports as `failed: ` and
/// the error.
/// The labels the inspector shows on `tab` for a target that declared once.
fn labels_on(tab: Tab, target: impl Fn(&mut glassmere_core::Ui<'_>)) -> Vec<String> {
    let mut context = Context::new();
    let mut recorder = Recorder::new(8);
    let stats = context.run(TARGET, &mut MonospaceMeasurer, |ui| target(ui));
    recorder.frame(
        stats,
        Duration::from_micros(500),
        Duration::from_micros(900),
    );
    let model = InspectorModel::capture(&context, "Target", TARGET, &recorder);
    let mut shown = Shown::new(Inspector::showing(tab), model);
    shown.frame();
    shown
        .context
        .snapshots()
        .into_iter()
        .map(|node| node.semantics.label)
        .collect()
}

#[test]
fn the_inspector_counts_one_frame_and_one_node_in_the_singular() {
    // The root alone is one node.
    let nothing = |_: &mut glassmere_core::Ui<'_>| {};
    let frames = labels_on(Tab::Frames, nothing);
    assert!(
        frames
            .iter()
            .any(|label| label.starts_with("1 frame recorded  ·  average declare")),
        "{frames:?}"
    );
    assert!(
        frames
            .iter()
            .any(|label| label.contains("  ·  1 node  ·  frame ")),
        "{frames:?}"
    );
    let scene = labels_on(Tab::Scene, nothing);
    assert!(
        scene.iter().any(|label| label.starts_with("1 node  ·  ")),
        "{scene:?}"
    );
}

#[test]
fn the_frames_tab_reports_a_written_export_and_a_failed_one_in_words() {
    fn shown_with(export: ExportStatus) -> Vec<String> {
        let mut context = Context::new();
        let recorder = Recorder::new(8);
        declare(&mut context, &mut Recorder::new(8), "Hello");
        let mut model = InspectorModel::capture(&context, "Target", TARGET, &recorder);
        model.export = Some(export);
        let mut shown = Shown::new(Inspector::showing(Tab::Frames), model);
        shown.frame();
        shown
            .context
            .snapshots()
            .into_iter()
            .map(|node| node.semantics.label)
            .collect()
    }

    let written = shown_with(ExportStatus::Written("/tmp/frames.csv".into()));
    assert!(written.contains(&"Written to /tmp/frames.csv".to_owned()));

    let failed = shown_with(ExportStatus::Failed("permission denied".into()));
    assert!(failed.contains(&"Export failed: permission denied".to_owned()));
    assert!(!failed.iter().any(|label| label.starts_with("Written to")));
}

#[test]
fn the_details_panel_lists_the_style_that_places_and_paints_a_box() {
    let mut context = Context::new();
    context.run(TARGET, &mut MonospaceMeasurer, |ui| {
        ui.keyed("page", |ui| {
            ui.column(Style::default(), |ui| {
                ui.keyed("box", |ui| {
                    ui.container(
                        Style {
                            border: 2.0,
                            z_index: 3,
                            ..Style::default().margin(8.0).opacity(0.5)
                        },
                        |_| {},
                    );
                });
            });
        });
    });
    let model = InspectorModel::capture(&context, "Target", TARGET, &Recorder::new(1));
    let mut shown = Shown::new(Inspector::default(), model);
    shown.frame();
    let tree = shown
        .context
        .find(&["inspector", "tabs", "$panel", "body", "tree"])
        .unwrap();
    shown.context.action(tree, Action::Focus);
    key(&mut shown.context, Key::End);
    shown.frame();
    let host = &shown.context;
    let line = |name: &str| {
        let id = host
            .find(&["inspector", "tabs", "$panel", "body", "details", name])
            .unwrap_or_else(|| panic!("no {name} line"));
        host.node(id).unwrap().semantics.label.clone()
    };
    let also = line("also");
    for wanted in ["margin", "border 2.0", "opacity 0.5", "z_index 3"] {
        assert!(also.contains(wanted), "{wanted} is not in {also}");
    }
    assert!(!also.contains("hidden"), "a default is left out: {also}");
}

const LONG_LABEL: &str =
    "A subtotal, its tax and the total are derived from the three values below, so press F12";

/// What the inspector's labels draw, in the order drawn.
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

fn one_line() -> f32 {
    MonospaceMeasurer
        .measure_styled("x", &TextStyle::default(), None)
        .height
}

#[test]
fn a_tree_row_wider_than_the_list_ends_with_an_ellipsis_and_has_all_of_it_in_a_tooltip() {
    let mut context = Context::new();
    context.run(TARGET, &mut MonospaceMeasurer, |ui| {
        ui.keyed("a_page_with_a_rather_long_key", |ui| ui.label(LONG_LABEL));
    });
    let model = InspectorModel::capture(&context, "Target", TARGET, &Recorder::new(1));
    let mut shown = Shown::new(Inspector::showing(Tab::Tree), model);
    shown.frame();
    let host = &shown.context;
    let row = host
        .snapshots()
        .into_iter()
        .find(|node| {
            node.semantics.role == Role::Label && node.semantics.label.contains("A subtotal")
        })
        .expect("a row for the label");
    let text = drawn(host)
        .into_iter()
        .find(|text| text.contains("a_page_with_a_rather"))
        .expect("the row is drawn");
    assert!(text.ends_with('\u{2026}'), "{text}");
    assert_eq!(
        row.description.as_deref(),
        Some(row.semantics.label.as_str())
    );
    // The markers that the cut took off the row are in the tooltip.
    assert!(
        row.semantics.label.ends_with('\u{25ae}'),
        "{}",
        row.semantics.label
    );
}

#[test]
fn an_event_row_wider_than_the_list_ends_with_an_ellipsis_and_has_all_of_it_in_a_tooltip() {
    let mut recorder = Recorder::new(8);
    recorder.event(
        1,
        format!("PointerMoved over {LONG_LABEL}, {LONG_LABEL}"),
        true,
    );
    let model = InspectorModel::capture(&Context::new(), "Target", TARGET, &recorder);
    let mut shown = Shown::new(Inspector::showing(Tab::Events), model);
    shown.frame();
    let host = &shown.context;
    let row = host
        .snapshots()
        .into_iter()
        .find(|node| {
            node.semantics.role == Role::Label && node.semantics.label.contains("PointerMoved")
        })
        .expect("a row for the event");
    let text = drawn(host)
        .into_iter()
        .find(|text| text.contains("PointerMoved"))
        .expect("the row is drawn");
    assert!(text.ends_with('\u{2026}'), "{text}");
    assert_eq!(
        row.description.as_deref(),
        Some(row.semantics.label.as_str())
    );
}

#[test]
fn a_state_row_longer_than_the_window_wraps() {
    let store = Store::new();
    let first = store.signal("a_signal_with_a_rather_long_name_one", 1i32);
    let second = store.signal("a_signal_with_a_rather_long_name_two", 2i32);
    let third = store.signal("a_signal_with_a_rather_long_name_three", 3i32);
    let reads = (first.clone(), second.clone(), third.clone());
    let sum = store.memo("sum", move || reads.0.get() + reads.1.get() + reads.2.get());
    let mut context = Context::new();
    context.run(TARGET, &mut MonospaceMeasurer, |ui| {
        ui.observe(&store);
        ui.keyed("sum", |ui| ui.label(format!("{}", sum.get())));
    });
    let model = InspectorModel::capture(&context, "Target", TARGET, &recorderless());
    let mut shown = Shown::new(Inspector::showing(Tab::State), model);
    shown.frame();
    let host = &shown.context;
    let height = |index: usize| {
        let id = host
            .find(&[
                "inspector",
                "tabs",
                "$panel",
                "state",
                &format!("state-{index}"),
            ])
            .expect("a row for every value");
        host.node(id).unwrap().bounds.height
    };
    assert!(height(3) > 1.5 * height(0), "{} {}", height(3), height(0));
}

#[test]
fn the_frame_summary_wraps_and_the_export_path_is_cut_instead_of_running_out_of_the_window() {
    let mut context = Context::new();
    let mut recorder = Recorder::new(8);
    declare(&mut context, &mut recorder, "Hello");
    let mut model = InspectorModel::capture(&context, "Target", TARGET, &recorder);
    model.export = Some(ExportStatus::Written(
        "C:/Users/someone/AppData/Local/Temp/glassmere/exports/inspector-frames-2026-12-11/\
         a-folder-for-this-run/frames-after-the-first-minute-of-the-session.csv"
            .into(),
    ));
    let mut shown = Shown::new(Inspector::showing(Tab::Frames), model);
    shown.frame();
    let host = &shown.context;
    let summary = host
        .find(&["inspector", "tabs", "$panel", "frames-tab", "summary"])
        .expect("the summary");
    let bounds = host.node(summary).unwrap().bounds;
    assert!(bounds.height > 1.5 * one_line(), "one line: {bounds:?}");
    assert!(
        bounds.x + bounds.width <= support::VIEWPORT.width,
        "{bounds:?}"
    );
    let path = host
        .find(&["inspector", "tabs", "$panel", "frames-tab", "path"])
        .expect("the export path");
    let bounds = host.node(path).unwrap().bounds;
    assert!(
        bounds.x + bounds.width <= support::VIEWPORT.width,
        "{bounds:?}"
    );
    assert!(
        drawn(host)
            .iter()
            .any(|text| text.starts_with("Written to") && text.ends_with('\u{2026}'))
    );
}

#[test]
fn the_details_panel_shows_a_grid_that_sets_only_its_implicit_tracks() {
    let mut context = Context::new();
    context.run(TARGET, &mut MonospaceMeasurer, |ui| {
        let style = Style {
            auto_rows: vec![glassmere_core::Track::Px(20.0)],
            ..Style::default()
        };
        ui.keyed("box", |ui| ui.container(style, |_| {}));
    });
    let model = InspectorModel::capture(&context, "Target", TARGET, &Recorder::new(1));
    let mut shown = Shown::new(Inspector::default(), model);
    shown.frame();
    let tree = shown
        .context
        .find(&["inspector", "tabs", "$panel", "body", "tree"])
        .unwrap();
    shown.context.action(tree, Action::Focus);
    key(&mut shown.context, Key::End);
    shown.frame();
    let grid = shown
        .context
        .find(&["inspector", "tabs", "$panel", "body", "details", "grid"])
        .expect("a grid line");
    let text = shown.context.node(grid).unwrap().semantics.label.clone();
    assert!(text.contains("Px(20.0)"), "{text}");
}
