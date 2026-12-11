//! Pins that `checkbox`, `radio`, `slider`, `spinner`, `tabs` and `tab` take a style: a width, a
//! padding or a background property changes their layout or their paint, and the ring of
//! `ShowOptions::selected` is drawn around each.
use glassmere_core::{App, Effects, Ui};
use glassmere_markup::{Markup, MarkupEvent, ShowOptions, Values};
use glassmere_scene::Size;
use glassmere_testing::Harness;

struct View {
    markup: Markup,
    values: Values,
    options: ShowOptions,
}

impl App for View {
    type Message = MarkupEvent;
    fn update(&mut self, event: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {
        self.values.apply(&event);
    }
    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        self.markup
            .show_with(ui, &self.values, &self.options, |event| event);
    }
}

fn show(source: &str, options: ShowOptions) -> Harness<View> {
    let markup = Markup::parse(source).unwrap();
    Harness::app(
        Size::new(800.0, 600.0),
        View {
            values: markup.defaults().clone(),
            markup,
            options,
        },
    )
}

/// An element of each of the six kinds, with where to put the properties.
fn source(kind: &str, properties: &str) -> String {
    let element = match kind {
        "checkbox" => format!("checkbox \"Box\" {{ {properties} }}"),
        "radio" => format!("radio \"Radio\" {{ option: 0; selected: 0; {properties} }}"),
        "slider" => format!("slider \"Level\" {{ {properties} }}"),
        "spinner" => format!("spinner \"Busy\" {{ {properties} }}"),
        "tabs" => format!(
            "tabs {{ {properties}\n tab \"One\" {{ label \"Page\" }}\n tab \"Two\" {{ label \"Other\" }} }}"
        ),
        "tab" => format!(
            "tabs {{ tab \"One\" {{ {properties}\n label \"Page\" }}\n tab \"Two\" {{ label \"Other\" }} }}"
        ),
        _ => unreachable!(),
    };
    format!("column {{ {element} }}")
}

const KINDS: [&str; 6] = ["checkbox", "radio", "slider", "spinner", "tabs", "tab"];

/// The size of the view's column, which is as large as its one element.
fn extent(kind: &str, properties: &str) -> (f32, f32) {
    let harness = show(&source(kind, properties), ShowOptions::default());
    let context = harness.context();
    let column = context.node(context.root()).unwrap().children[0];
    let bounds = context.node(column).unwrap().bounds;
    (bounds.width, bounds.height)
}

fn scene(kind: &str, properties: &str) -> String {
    show(&source(kind, properties), ShowOptions::default()).snapshot_scene()
}

/// A size property changes the size of the view.
#[test]
fn a_width_changes_the_size_of_each_of_the_six() {
    for kind in KINDS {
        assert_ne!(
            extent(kind, ""),
            extent(kind, "width: 333; height: 77"),
            "{kind}"
        );
    }
}

/// A padding property changes the size of the view.
#[test]
fn a_padding_changes_the_size_of_each_of_the_six() {
    for kind in KINDS {
        assert_ne!(extent(kind, ""), extent(kind, "padding: 21"), "{kind}");
    }
}

/// A background property changes what is painted, and not the size of the view.
#[test]
fn a_background_changes_the_paint_of_each_of_the_six() {
    for kind in KINDS {
        let plain = scene(kind, "");
        let painted = scene(kind, "background: #12ab34");
        assert_ne!(plain, painted, "{kind}");
        assert!(painted.contains("#12ab34"), "{kind}: {painted}");
        assert_eq!(
            extent(kind, ""),
            extent(kind, "background: #12ab34"),
            "{kind}"
        );
    }
}

/// A style property is laid over the default look of a checkbox, which has the padding of a
/// button.
#[test]
fn a_style_property_of_a_checkbox_is_laid_over_the_default_look() {
    // `Style::button()` gives the box its padding: a background alone leaves the size as it was.
    let size = |properties: &str| {
        let harness = show(&source("checkbox", properties), ShowOptions::default());
        harness
            .context()
            .node(harness.by_label("Box"))
            .unwrap()
            .bounds
    };
    assert_eq!(size(""), size("background: #12ab34"));
    assert_eq!(size("width: 300").width, 300.0);
    assert_eq!(size("width: 300").height, size("").height);
}

/// A spinner given a style without a size is as large as the one without a style.
#[test]
fn a_spinner_with_a_style_but_no_size_keeps_the_default_size() {
    let size = |properties: &str| {
        let harness = show(&source("spinner", properties), ShowOptions::default());
        harness
            .context()
            .node(harness.by_label("Busy"))
            .unwrap()
            .bounds
    };
    assert_eq!(size("background: #12ab34"), size(""));
    assert_eq!(size("").width, 24.0);
    assert_eq!(size("width: 40; height: 30").width, 40.0);
}

/// The ring is a shadow of the selected element's own style.
#[test]
fn the_ring_is_drawn_around_each_of_the_six() {
    for (index, kind) in KINDS.iter().enumerate() {
        let plain = show(&source(kind, ""), ShowOptions::default());
        // The elements are numbered in the order the parser meets them: the column is 0.
        let id = if *kind == "tab" { 2 } else { 1 };
        let ringed = show(&source(kind, ""), ShowOptions::default().selected(Some(id)));
        assert_ne!(
            plain.snapshot_scene(),
            ringed.snapshot_scene(),
            "{index} {kind}"
        );
        let shadows = |harness: &Harness<View>| {
            harness
                .context()
                .snapshots()
                .into_iter()
                .filter(|node| {
                    harness
                        .context()
                        .details(node.id)
                        .unwrap()
                        .style
                        .shadow
                        .is_some()
                })
                .count()
        };
        assert_eq!(shadows(&plain), 0, "{kind}");
        assert_eq!(shadows(&ringed), 1, "{kind}");
    }
}

/// A point on a styled widget of each of the six leads back to its element; for a `tab`, a point
/// in the padding around its page.
#[test]
fn a_point_on_a_styled_widget_leads_back_to_its_element() {
    for kind in KINDS {
        let harness = show(&source(kind, "padding: 9"), ShowOptions::default());
        let label = match kind {
            "checkbox" => "Box",
            "radio" => "Radio",
            "slider" => "Level",
            "spinner" => "Busy",
            "tabs" => "One",
            _ => "Page",
        };
        let bounds = harness
            .context()
            .node(harness.by_label(label))
            .unwrap()
            .bounds;
        let point = if kind == "tab" {
            glassmere_scene::Point {
                x: bounds.x - 4.0,
                y: bounds.y - 4.0,
            }
        } else {
            glassmere_scene::Point {
                x: bounds.x + bounds.width / 2.0,
                y: bounds.y + bounds.height / 2.0,
            }
        };
        let picked = Markup::pick(harness.context(), point).unwrap();
        assert_eq!(harness.state().markup.element(picked).unwrap().kind, kind);
    }
}

/// Without a class or a style property there is no box around a `slider`, `tabs` or the page of
/// a `tab`: they are children of their parent as before. With one, the box is the child.
#[test]
fn a_box_is_added_only_when_the_element_has_a_style() {
    let parent_of = |kind: &str, properties: &str, label: &str| {
        let harness = show(&source(kind, properties), ShowOptions::default());
        let node = harness.by_label(label);
        let parent = harness.context().node(node).unwrap().parent.unwrap();
        harness.context().details(parent).unwrap().key
    };
    for (kind, label) in [("slider", "Level"), ("tab", "Page")] {
        let plain = parent_of(kind, "", label);
        let styled = parent_of(kind, "padding: 4", label);
        assert_ne!(plain, styled, "{kind}");
        assert!(
            styled.ends_with("gm1") || styled.ends_with("gm2"),
            "{kind}: {styled}"
        );
    }
    // The slider's parent without a style is the column, which is the view's first element.
    assert!(parent_of("slider", "", "Level").ends_with("gm0"));
}

/// A tab whose page is not shown has no box, so the ring has nothing to be drawn on.
#[test]
fn a_tab_that_is_not_shown_has_no_ring_and_its_content_is_not_declared() {
    let source =
        "tabs {\n tab \"One\" { label \"Page\" }\n tab \"Two\" { padding: 5; label \"Other\" }\n}";
    // The elements: 0 tabs, 1 tab One, 2 its label, 3 tab Two, 4 its label.
    let harness = show(source, ShowOptions::default().selected(Some(3)));
    assert!(harness.query_label("Other").is_none());
    let rings = harness
        .context()
        .snapshots()
        .into_iter()
        .filter(|node| {
            harness
                .context()
                .details(node.id)
                .unwrap()
                .style
                .shadow
                .is_some()
        })
        .count();
    assert_eq!(rings, 0);
}
