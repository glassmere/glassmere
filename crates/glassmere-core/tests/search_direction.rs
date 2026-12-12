use glassmere_core::{
    Context, Direction, Label, MonospaceMeasurer, ResolvedText, Style, TextStyle, TextWrap, Theme,
};
#[cfg(feature = "regex")]
use glassmere_core::{FindState, TextDocument};
use glassmere_scene::{Size, TextGeometry, TextMeasurer, TextSpan};

/// Finds matches the way the find bar does, by hand.
#[cfg(feature = "regex")]
fn matches(document: &TextDocument, state: &mut FindState) -> Vec<String> {
    state.refresh(document);
    let text = document.text();
    state
        .matches()
        .iter()
        .map(|range| text[range.clone()].to_owned())
        .collect()
}

#[cfg(feature = "regex")]
#[test]
fn the_find_bar_searches_by_pattern_and_says_why_a_bad_one_found_nothing() {
    let document = TextDocument::from_text("alpha 12 beta\nAlpha 345 gamma\n");
    let mut state = FindState::default();
    state.open = true;
    state.query = "[0-9]+".into();
    state.regex = true;
    assert_eq!(matches(&document, &mut state), ["12", "345"]);
    assert_eq!(state.error(), None);

    // Case follows the same flag as a plain search.
    state.query = "alpha".into();
    assert_eq!(matches(&document, &mut state), ["alpha", "Alpha"]);
    state.case_sensitive = true;
    assert_eq!(matches(&document, &mut state), ["alpha"]);

    // An anchor means the edge of a line.
    state.query = "^Alpha".into();
    assert_eq!(matches(&document, &mut state), ["Alpha"]);

    // A pattern that cannot be compiled reports why and finds nothing.
    state.query = "([0-9]".into();
    assert!(matches(&document, &mut state).is_empty());
    let error = state.error().expect("an error");
    assert!(!error.is_empty() && error.len() < 200, "{error}");

    // An empty pattern is not an error, and a literal search still works.
    state.query = String::new();
    assert!(matches(&document, &mut state).is_empty() && state.error().is_none());
    state.regex = false;
    state.query = "beta".into();
    assert_eq!(matches(&document, &mut state), ["beta"]);
    assert_eq!(state.error(), None);
}

/// The monospace measurer, noting the base direction each text is measured with.
#[derive(Default)]
struct Told {
    bases: Vec<(String, Option<bool>)>,
}

impl Told {
    fn base(&self, text: &str) -> Option<bool> {
        let (_, base) = self
            .bases
            .iter()
            .find(|(told, _)| told == text)
            .expect(text);
        *base
    }
}

impl TextMeasurer for Told {
    fn measure_styled(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> Size {
        self.bases.push((text.to_owned(), style.base));
        MonospaceMeasurer.measure_styled(text, style, width)
    }

    fn geometry(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> TextGeometry {
        MonospaceMeasurer.geometry(text, style, width)
    }

    fn geometry_rich(
        &mut self,
        spans: &[TextSpan],
        style: &TextStyle,
        width: Option<f32>,
    ) -> TextGeometry {
        MonospaceMeasurer.geometry_rich(spans, style, width)
    }
}

#[test]
fn a_paragraph_can_be_forced_to_start_in_one_direction() {
    // The style says what the text system is told.
    let forced = Style::default().base_direction(Direction::Rtl);
    let resolved = forced.resolve_text(&ResolvedText::from_theme(&Theme::dark()));
    assert_eq!(resolved.base_direction, Some(Direction::Rtl));
    assert_eq!(resolved.text_style(TextWrap::None).base, Some(true));

    // It is inherited, and left to the text when nobody forces it.
    let inside = Style::default().resolve_text(&resolved);
    assert_eq!(inside.base_direction, Some(Direction::Rtl));
    let plain = Style::default().resolve_text(&ResolvedText::from_theme(&Theme::dark()));
    assert_eq!(plain.text_style(TextWrap::None).base, None);
    assert_eq!(
        Style::default()
            .base_direction(Direction::Ltr)
            .resolve_text(&resolved)
            .text_style(TextWrap::None)
            .base,
        Some(false),
        "an inner paragraph may force the other way"
    );

    // And a laid out tree tells it to the measurer, label by label.
    let mut told = Told::default();
    Context::new().run(Size::new(400.0, 300.0), &mut told, |ui| {
        ui.column(Style::default().base_direction(Direction::Rtl), |ui| {
            ui.keyed("inherits", |ui| ui.label("inherits"));
            ui.keyed("other-way", |ui| {
                ui.label(
                    Label::new("other way").style(Style::default().base_direction(Direction::Ltr)),
                );
            });
        });
        ui.keyed("free", |ui| ui.label("free"));
    });
    assert_eq!(told.base("inherits"), Some(true));
    assert_eq!(told.base("other way"), Some(false));
    assert_eq!(told.base("free"), None);
}
