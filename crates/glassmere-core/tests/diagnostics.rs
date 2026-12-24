use glassmere_core::Label;
use glassmere_core::{
    Context, DiagnosticKind, Event, FontFamily, HUGE_CHILDREN, ImageOptions, ItemId, Length,
    ListModel, ListState, MonospaceMeasurer, RELAYOUT_FRAMES, REPAINT_FRAMES, Style, Tab, TextWrap,
    UNSTABLE_ID_FRAMES, Ui, VirtualListOptions,
};
use glassmere_scene::{Color, Point, Size};

const ROOT: Size = Size::new(800.0, 600.0);

fn frame(context: &mut Context, view: impl FnOnce(&mut Ui<'_>)) {
    context.run(ROOT, &mut MonospaceMeasurer, view);
}

fn kinds(context: &Context) -> Vec<DiagnosticKind> {
    context
        .diagnostics()
        .iter()
        .map(|entry| entry.kind)
        .collect()
}

/// A frame where the container "churning" is keyed by the frame number.
fn churning_frame(context: &mut Context, round: u32) {
    frame(context, |ui| {
        ui.keyed("stable", |ui| {
            ui.column(Style::default(), |ui| {
                for item in 0..4 {
                    ui.keyed(format!("row-{item}"), |ui| {
                        ui.label(format!("stable {item} at {round}"));
                    });
                }
            });
        });
        ui.keyed("churning", |ui| {
            ui.column(Style::default(), |ui| {
                for item in 0..4 {
                    // The frame number in the key makes every row a new widget.
                    ui.keyed(format!("row-{item}-{round}"), |ui| ui.label("unstable"));
                }
            });
        });
    });
}

#[test]
fn keys_that_change_every_frame_are_reported_once_with_their_container() {
    let mut context = Context::new();
    assert_eq!(context.diagnostics_enabled(), cfg!(debug_assertions));
    context.set_diagnostics(true);
    // The first frame creates the rows; each later one replaces them. One
    // replacement short of the threshold is still quiet.
    let threshold = u32::from(UNSTABLE_ID_FRAMES);
    for round in 0..threshold {
        churning_frame(&mut context, round);
    }
    assert!(context.diagnostics().is_empty());
    churning_frame(&mut context, threshold);
    assert_eq!(kinds(&context), [DiagnosticKind::UnstableIds]);
    // The streak goes on, and the report is not repeated for it.
    for round in threshold + 1..threshold + 5 {
        churning_frame(&mut context, round);
    }
    let entries = context.diagnostics();
    assert_eq!(kinds(&context), [DiagnosticKind::UnstableIds]);
    assert_eq!(entries[0].count, 1);
    assert_eq!(entries[0].path, "churning");
    assert_eq!(entries[0].node, context.find(&["churning"]));
    assert!(entries[0].message.contains("4 children"));

    // A list that really changes (one row added per frame) is not churn.
    let mut context = Context::new();
    context.set_diagnostics(true);
    for round in 0..30 {
        frame(&mut context, |ui| {
            for item in 0..=round {
                ui.keyed(format!("row-{item}"), |ui| ui.label("grows"));
            }
        });
    }
    assert!(context.diagnostics().is_empty());
}

/// A wrapped label that re-measures whenever its text changes, though the two
/// strings it alternates between always measure the same.
fn ticking_frame(context: &mut Context, round: u32) {
    frame(context, |ui| {
        ui.keyed("ticker", |ui| {
            ui.label(
                Label::new(if round.is_multiple_of(2) {
                    "tick"
                } else {
                    "tock"
                })
                .style(
                    Style::default()
                        .width(Length::Px(200.0))
                        .wrap(TextWrap::Word),
                ),
            );
        });
    });
}

/// What the report advises has to end it.
#[test]
fn a_ticking_text_needs_no_layout_once_it_does_not_wrap() {
    let report = |wrap: TextWrap| {
        let mut context = Context::new();
        context.set_diagnostics(true);
        for round in 0..=RELAYOUT_FRAMES {
            frame(&mut context, |ui| {
                let text = if round.is_multiple_of(2) {
                    "tick"
                } else {
                    "tock"
                };
                let fixed = Style::default()
                    .width(Length::Px(200.0))
                    .height(Length::Px(40.0));
                ui.label(Label::new(text).style(fixed.wrap(wrap)));
            });
        }
        let entry = context.diagnostics().first()?;
        Some(entry.message.clone())
    };
    assert_eq!(report(TextWrap::None), None);
    let wrapped = report(TextWrap::Word).expect("the lines of a wrapped text are laid out");
    assert!(wrapped.contains("wrap"), "{wrapped}");
}

/// Thirty cells whose color changes every frame, so each one paints again.
fn repainting_frame(context: &mut Context, round: u32) {
    frame(context, |ui| {
        for item in 0..30 {
            ui.keyed(format!("cell-{item}"), |ui| {
                ui.label(Label::new("cell").style(Style::default().foreground(Color(
                    200,
                    (round % 200) as u8,
                    0,
                    255,
                ))));
            });
        }
    });
}

#[test]
fn layout_that_never_moves_anything_and_wholesale_repaints_are_reported() {
    // The first frame places everything, so the streak of frames that move
    // nothing starts with the second. One frame short of the threshold is
    // quiet, the threshold reports, and the streak going on does not report
    // again.
    let mut context = Context::new();
    context.set_diagnostics(true);
    for round in 0..RELAYOUT_FRAMES {
        ticking_frame(&mut context, round);
    }
    assert!(context.diagnostics().is_empty());
    ticking_frame(&mut context, RELAYOUT_FRAMES);
    assert_eq!(kinds(&context), [DiagnosticKind::Relayout]);
    for round in RELAYOUT_FRAMES + 1..RELAYOUT_FRAMES + 5 {
        ticking_frame(&mut context, round);
    }
    let entries = context.diagnostics();
    assert_eq!(kinds(&context), [DiagnosticKind::Relayout]);
    assert_eq!(entries[0].count, 1);
    assert_eq!(entries[0].path, "ticker");

    // The first frame paints everything, so it starts the streak.
    let mut context = Context::new();
    context.set_diagnostics(true);
    for round in 0..REPAINT_FRAMES - 1 {
        repainting_frame(&mut context, round);
    }
    assert!(context.diagnostics().is_empty());
    repainting_frame(&mut context, REPAINT_FRAMES - 1);
    assert_eq!(kinds(&context), [DiagnosticKind::Repaint]);
    for round in REPAINT_FRAMES..REPAINT_FRAMES + 5 {
        repainting_frame(&mut context, round);
    }
    assert_eq!(kinds(&context), [DiagnosticKind::Repaint]);
    assert_eq!(context.diagnostics()[0].count, 1);
    assert!(context.diagnostics()[0].node.is_none());

    // A tree that settles is quiet.
    let mut context = Context::new();
    context.set_diagnostics(true);
    for _ in 0..REPAINT_FRAMES + 5 {
        frame(&mut context, |ui| {
            for item in 0..30 {
                ui.keyed(format!("cell-{item}"), |ui| ui.label("cell"));
            }
        });
    }
    assert!(context.diagnostics().is_empty());
}

#[test]
fn controls_without_a_name_are_reported_and_tooltips_or_labels_fix_them() {
    let mut context = Context::new();
    context.set_diagnostics(true);
    frame(&mut context, |ui| {
        ui.keyed("empty", |ui| ui.button(""));
        ui.keyed("link", |ui| ui.link(""));
        ui.keyed("symbol", |ui| ui.button("→"));
        ui.keyed("described", |ui| ui.button("→"));
        ui.tooltip("Next page");
        ui.keyed("named", |ui| ui.button("Next"));
        ui.keyed("field", |ui| ui.text_input("", "", |_: String| ()));
        // Built-in widgets name their own symbol buttons.
        ui.keyed("tabs", |ui| {
            ui.tabs(
                0,
                &[Tab::closable("notes.md")],
                |_: usize| (),
                |ui, _| {
                    ui.label("panel");
                },
            );
        });
    });
    let mut reported: Vec<(String, bool)> = context
        .diagnostics()
        .iter()
        .map(|entry| {
            assert_eq!(entry.kind, DiagnosticKind::Inaccessible);
            (entry.path.clone(), entry.message.contains("symbols"))
        })
        .collect();
    reported.sort();
    assert_eq!(
        reported,
        [
            ("empty".to_owned(), false),
            ("field".to_owned(), false),
            ("link".to_owned(), false),
            ("symbol".to_owned(), true),
        ]
    );
    // Unchanged controls are not reported again on later frames.
    let count = context.diagnostics()[0].count;
    frame(&mut context, |ui| {
        ui.keyed("empty", |ui| ui.button(""));
    });
    assert!(
        context
            .diagnostics()
            .iter()
            .all(|entry| entry.count == count)
    );
}

#[test]
fn oversized_layers_and_huge_containers_are_reported_and_checks_can_be_turned_off() {
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("faded", |ui| {
            ui.container(
                Style::default()
                    .width(Length::Px(3000.0))
                    .height(Length::Px(2000.0))
                    .opacity(0.5),
                |ui| ui.label("content"),
            );
        });
        ui.keyed("small", |ui| {
            ui.container(
                Style::default()
                    .width(Length::Px(300.0))
                    .height(Length::Px(200.0))
                    .opacity(0.5),
                |ui| ui.label("content"),
            );
        });
        ui.keyed("everything", |ui| {
            ui.column(Style::default(), |ui| {
                for item in 0..=HUGE_CHILDREN {
                    ui.keyed(format!("row-{item}"), |ui| ui.label("row"));
                }
            });
        });
    };
    let mut context = Context::new();
    context.set_diagnostics(true);
    frame(&mut context, view);
    let mut found: Vec<(DiagnosticKind, String)> = context
        .diagnostics()
        .iter()
        .map(|entry| (entry.kind, entry.path.clone()))
        .collect();
    found.sort_by(|a, b| a.1.cmp(&b.1));
    assert_eq!(
        found,
        [
            (DiagnosticKind::HugeCollection, "everything".to_owned()),
            (DiagnosticKind::OversizedLayer, "faded".to_owned()),
        ]
    );
    assert!(
        context.diagnostics()[0].message.contains("501")
            || context.diagnostics()[1].message.contains("501")
    );
    context.clear_diagnostics();
    assert!(context.diagnostics().is_empty());

    let mut quiet = Context::new();
    quiet.set_diagnostics(false);
    frame(&mut quiet, view);
    assert!(quiet.diagnostics().is_empty());
}

/// Files that could not be used, and font families that are not there.
#[test]
fn resources_that_fail_and_fonts_that_are_missing_are_reported() {
    let mut context = Context::new();
    context.set_diagnostics(true);
    let path = std::path::Path::new("logo.png");
    context.run(ROOT, &mut MonospaceMeasurer, |ui| {
        ui.keyed("logo", |ui| ui.image_file(path, ImageOptions::default()));
        ui.keyed("title", |ui| {
            ui.label(Label::new("Title").style(Style {
                font_family: Some(FontFamily::Named("Nonesuch".into())),
                ..Style::default()
            }));
        });
    });
    // The host tells the framework what it could not decode.
    context.set_image_file(path, Err("not a PNG".into()));
    let resource = context
        .diagnostics()
        .iter()
        .find(|entry| entry.kind == DiagnosticKind::Resource)
        .expect("the failed image");
    assert!(resource.message.contains("logo.png") && resource.message.contains("not a PNG"));
    // The same failure again is one entry, not two.
    context.set_image_file(path, Err("not a PNG".into()));
    assert_eq!(
        context
            .diagnostics()
            .iter()
            .filter(|entry| entry.kind == DiagnosticKind::Resource)
            .count(),
        1
    );

    // The families a style named are offered to the host, which knows which
    // fonts are installed.
    assert_eq!(context.requested_families(), ["Nonesuch"]);
    context.report_font("font families not installed: Nonesuch");
    assert!(
        context
            .diagnostics()
            .iter()
            .any(|entry| entry.kind == DiagnosticKind::Font && entry.message.contains("Nonesuch"))
    );
}

struct Endless;

impl ListModel for Endless {
    fn len(&self) -> usize {
        1000
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        Some(id.0 as usize)
    }
    fn label(&self, index: usize) -> String {
        format!("Row {index}")
    }
}

#[test]
fn a_virtual_list_that_scrolls_a_row_a_frame_has_stable_keys() {
    let mut context = Context::new();
    context.set_diagnostics(true);
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("list", |ui| {
            let options = VirtualListOptions {
                height: 300.0,
                row_height: 30.0,
                ..VirtualListOptions::default()
            };
            ui.virtual_list(&Endless, &ListState::default(), options, |_| ());
        });
    };
    frame(&mut context, view);
    context.event(Event::pointer_moved(Point { x: 50.0, y: 50.0 }));
    // Past the rows kept above the view, so that each step drops one row and
    // adds one.
    context.event(Event::scroll(0.0, 600.0));
    frame(&mut context, view);
    for _ in 0..2 * UNSTABLE_ID_FRAMES {
        context.event(Event::scroll(0.0, 30.0));
        frame(&mut context, view);
        assert!(context.stats().created > 0 && context.stats().removed > 0);
    }
    assert!(
        context.diagnostics().is_empty(),
        "{:?}",
        context.diagnostics()
    );
}

#[test]
fn a_log_that_drops_its_oldest_row_for_a_new_one_has_stable_keys() {
    for newest_first in [false, true] {
        let mut context = Context::new();
        context.set_diagnostics(true);
        for round in 0..2 * u32::from(UNSTABLE_ID_FRAMES) {
            frame(&mut context, |ui| {
                ui.column(Style::default(), |ui| {
                    for place in 0..5 {
                        let line = round + if newest_first { 5 - place } else { place };
                        ui.keyed(line.to_string(), |ui| ui.label(format!("Line {line}")));
                    }
                });
            });
        }
        assert_eq!((context.stats().created, context.stats().removed), (1, 1));
        assert!(kinds(&context).is_empty(), "newest first: {newest_first}");
    }
}

/// So many lines, newest first, numbered by age.
struct Log(u64);

impl ListModel for Log {
    fn len(&self) -> usize {
        self.0 as usize
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(self.0 - 1 - index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        self.0.checked_sub(id.0 + 1).map(|index| index as usize)
    }
    fn label(&self, index: usize) -> String {
        format!("Line {}", self.item_id(index).0)
    }
}

#[test]
fn a_list_that_gets_more_new_rows_than_it_shows_has_stable_keys() {
    let mut context = Context::new();
    context.set_diagnostics(true);
    for round in 1..=2 * u64::from(UNSTABLE_ID_FRAMES) {
        frame(&mut context, |ui| {
            ui.keyed("list", |ui| {
                let options = VirtualListOptions::default();
                ui.virtual_list(&Log(round * 100), &ListState::default(), options, |_| ());
            });
        });
    }
    assert!(context.stats().created > 1);
    assert_eq!(context.stats().created, context.stats().removed);
    assert_eq!(kinds(&context), []);
}

/// A list whose ids change with every declaration.
struct Restless(u64);

impl ListModel for Restless {
    fn len(&self) -> usize {
        4
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(self.0 * 10 + index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        usize::try_from(id.0.checked_sub(self.0 * 10)?).ok()
    }
    fn label(&self, index: usize) -> String {
        format!("Row {index}")
    }
}

#[test]
fn ids_that_change_every_frame_are_reported_in_a_virtual_list_too() {
    let mut context = Context::new();
    context.set_diagnostics(true);
    for round in 0..2 * u64::from(UNSTABLE_ID_FRAMES) {
        frame(&mut context, |ui| {
            ui.keyed("list", |ui| {
                let options = VirtualListOptions::default();
                ui.virtual_list(&Restless(round), &ListState::default(), options, |_| ());
            });
        });
    }
    assert_eq!(kinds(&context), [DiagnosticKind::UnstableIds]);
}
