//! Unit tests for the parent module, kept in their own file so the module itself stays short.

use super::*;
use crate::app::Handler;
use crate::collections::{FastMap, FastSet};
use crate::testing_rng::next_random;
use crate::{Button, Label, Length, Link, MonospaceMeasurer};
use alloc::vec;
use glassmere_scene::{Size, TextWrap};

#[track_caller]
fn here() -> &'static Location<'static> {
    Location::caller()
}

/// Places that differ by line only, by column only, by both and by file
/// only, more of them than a scope counts in its array.
fn places() -> Vec<&'static Location<'static>> {
    let mut places = vec![
        here(),
        here(),
        here(),
        here(),
        here(),
        here(),
        here(),
        here(),
        here(),
        here(),
    ];
    places.extend([here(), here(), here(), here()]);
    // Line 1, column 1 of four files. Two names are as long as the first and
    // differ from it by one byte each, in the whole words of the file name
    // and in the rest of it that does not fill a word.
    places.extend([
        include!("places/first.rs"),
        include!("places/second.rs"),
        include!("places/fxrst.rs"),
        include!("places/firsx.rs"),
    ]);
    places
}

#[test]
fn places_are_the_same_exactly_when_they_are_equal() {
    let places = places();
    assert!(places.len() > SITES_INLINE);
    let differ = |by: fn(&Location<'_>, &Location<'_>) -> bool| {
        places.iter().any(|a| places.iter().any(|b| by(a, b)))
    };
    assert!(differ(
        |a, b| a.line() != b.line() && a.column() == b.column()
    ));
    assert!(differ(
        |a, b| a.line() == b.line() && a.column() != b.column()
    ));
    assert!(differ(
        |a, b| a.line() != b.line() && a.column() != b.column()
    ));
    assert!(differ(|a, b| {
        a.line() == b.line() && a.column() == b.column() && a.file() != b.file()
    }));
    for a in &places {
        for b in &places {
            assert_eq!(same_site(a, b), a == b, "{a} and {b}");
        }
    }
}

#[test]
fn calls_from_one_line_are_counted_in_order() {
    let mut sites = Sites::default();
    for expected in 0..20 {
        assert_eq!(sites.next(here()), expected);
    }
}

#[test]
fn the_counts_of_the_first_places_carry_over_to_the_table() {
    let places = places();
    let mut sites = Sites::default();
    // The array holds the first few places, one more call each than the
    // one before.
    for (index, place) in places.iter().take(SITES_INLINE).enumerate() {
        for expected in 0..=index as u32 {
            assert_eq!(sites.next(place), expected);
        }
    }
    assert!(sites.spilled.is_none());
    // The next place does not fit and moves the counts into a table.
    for place in &places[SITES_INLINE..] {
        assert_eq!(sites.next(place), 0);
        assert_eq!(sites.next(place), 1);
    }
    assert!(sites.spilled.is_some());
    for (index, place) in places.iter().take(SITES_INLINE).enumerate() {
        assert_eq!(sites.next(place), index as u32 + 1);
    }
}

#[test]
fn sites_number_calls_like_a_table_of_counts() {
    let places = places();
    let mut state = 0x9e37_79b9_7f4a_7c15;
    for round in 0..400 {
        let distinct = 1 + round % places.len();
        let mut sites = Sites::default();
        let mut table: FastMap<&Location<'_>, u32> = FastMap::default();
        for call in 0..next_random(&mut state) % 200 {
            let place = places[(next_random(&mut state) % distinct as u64) as usize];
            let count = table.entry(place).or_default();
            *count += 1;
            assert_eq!(
                sites.next(place),
                *count - 1,
                "call {call} of round {round}"
            );
        }
    }
}

/// The first `size` keys of a family of names, panels and call sites.
/// A name and a panel share their text, and a call site comes back with
/// a higher count once the places are used up.
fn alphabet(size: usize) -> Vec<WidgetKey> {
    let places = places();
    (0..size)
        .map(|index| {
            let at = index / 3;
            match index % 3 {
                0 => WidgetKey::Named(format!("k{at}")),
                1 => WidgetKey::Panel(format!("k{at}")),
                _ => WidgetKey::Site(places[at % places.len()], (at / places.len()) as u32),
            }
        })
        .collect()
}

/// The hashes a scope is tried with: its own, one that is the same for
/// every key, and one that tells only four keys apart.
const DIGESTS: [fn(&KeyState, &WidgetKey) -> u64; 3] =
    [digest_of, |_, _| 0, |state, key| digest_of(state, key) & 3];

/// What `Ui::push` does with a key: take it, and put its element in the
/// scope if it was free.
fn claim(
    keys: &mut Keys,
    elements: &mut Vec<Element>,
    key: &WidgetKey,
    digest: fn(&KeyState, &WidgetKey) -> u64,
) -> bool {
    let free = keys.claim_with(elements, key, digest, || None);
    if free {
        elements.push(Element::new(key.clone(), Kind::Label));
    }
    free
}

#[test]
fn keys_are_the_same_exactly_when_they_are_equal() {
    let keys = alphabet(90);
    for a in &keys {
        for b in &keys {
            assert_eq!(a.same(b), a == b, "{a:?} and {b:?}");
        }
    }
}

#[test]
fn a_call_site_hashes_by_its_content() {
    use core::hash::BuildHasher;
    // The same place at another address.
    let one = here();
    let other: &'static Location<'static> = Box::leak(Box::new(*one));
    assert_eq!(one, other);
    assert!(!core::ptr::eq(one, other), "the places are one location");
    let state = KeyState::default();
    let hash = |key: WidgetKey| state.hash_one(key);
    assert_eq!(
        hash(WidgetKey::Site(one, 3)),
        hash(WidgetKey::Site(other, 3))
    );
    let places = places();
    let base = WidgetKey::Site(places[0], 0);
    let mut seen = vec![hash(base.clone())];
    for key in [
        WidgetKey::Site(places[0], 1),
        WidgetKey::Site(places[1], 0),
        WidgetKey::Site(places[SITES_INLINE + 6], 0),
        WidgetKey::Site(places[SITES_INLINE + 7], 0),
    ] {
        assert_ne!(key, base);
        seen.push(hash(key));
    }
    // Places that differ in nothing but the column, or in nothing but a byte
    // of a file name as long as the other, are different keys too.
    let by_column = [places[10], places[11]];
    assert_eq!(by_column[0].line(), by_column[1].line());
    assert_ne!(by_column[0].column(), by_column[1].column());
    let (first, in_words, in_rest) = (
        places[SITES_INLINE + 6],
        places[SITES_INLINE + 8],
        places[SITES_INLINE + 9],
    );
    let whole_words = first.file().len() / 8 * 8;
    let differing = |other: &Location<'_>| {
        assert_eq!(other.line(), first.line());
        assert_eq!(other.column(), first.column());
        assert_eq!(other.file().len(), first.file().len());
        let at = first.file().bytes().zip(other.file().bytes());
        let mut at = at.enumerate().filter(|(_, (a, b))| a != b);
        let (index, _) = at.next().expect("the file names differ");
        assert!(at.next().is_none(), "by one byte");
        index
    };
    assert!(differing(in_words) < whole_words);
    assert!(differing(in_rest) >= whole_words);
    for [a, b] in [by_column, [first, in_words], [first, in_rest]] {
        assert_ne!(hash(WidgetKey::Site(a, 0)), hash(WidgetKey::Site(b, 0)));
    }
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), 5);
}

#[test]
fn names_hash_by_their_kind_and_all_their_bytes() {
    use core::hash::BuildHasher;
    let state = KeyState::default();
    let hash = |key: WidgetKey| state.hash_one(key);
    assert_ne!(
        hash(WidgetKey::Named("a".into())),
        hash(WidgetKey::Panel("a".into()))
    );
    assert_ne!(
        hash(WidgetKey::Named("a".into())),
        hash(WidgetKey::Named("a\0".into()))
    );
    assert_ne!(
        hash(WidgetKey::Panel("abcdefgh".into())),
        hash(WidgetKey::Panel("abcdefgh\0\0".into()))
    );
}

#[test]
#[cfg(feature = "std")]
fn a_scope_of_names_chosen_to_collide_costs_a_few_comparisons_each() {
    use crate::collections::tests::{one_bucket, one_hash, padded, pairs};
    use alloc::string::ToString;
    let rows = (0..10_000).map(|n| format!("row-{n}")).collect();
    let ids = (100_000_000..100_010_000u32)
        .map(|n| n.to_string())
        .collect();
    for (label, names) in [
        ("one hash", one_hash(10_000)),
        ("pairs", pairs(10_000)),
        ("one bucket", one_bucket(10_000)),
        ("padded", padded(10_000)),
        ("rows", rows),
        ("ids", ids),
    ] {
        let mut keys = Keys::default();
        let mut elements = Vec::new();
        KEY_COMPARISONS.with(|count| count.set(0));
        for name in names {
            assert!(claim(
                &mut keys,
                &mut elements,
                &WidgetKey::Named(name),
                digest_of
            ));
        }
        let compared = KEY_COMPARISONS.with(core::cell::Cell::get);
        assert!(compared < 20_000, "{label}: {compared} comparisons");
    }
}

#[test]
fn keys_are_taken_exactly_like_the_members_of_a_set() {
    let mut state = 0x2545_f491_4f6c_dd1d;
    let (mut indexed, mut retired) = (0, 0);
    for digest in DIGESTS {
        for round in 0..300 {
            let alphabet = alphabet(1 + round % 120);
            let pick = |state: &mut u64| {
                alphabet[(next_random(state) % alphabet.len() as u64) as usize].clone()
            };
            let mut keys = Keys::default();
            let mut elements: Vec<Element> = Vec::new();
            let mut set: FastSet<WidgetKey> = FastSet::default();
            let mut declared = None;
            for step in 0..next_random(&mut state) % 160 {
                match next_random(&mut state) % 10 {
                    0 | 1 => {
                        // `Ui::take_declared`.
                        if let Some(index) = declared.take()
                            && index + 1 == elements.len()
                            && let Some(element) = elements.pop()
                        {
                            keys.retire_with(element.key, elements.len(), digest);
                        }
                    }
                    2 if step == 0 || next_random(&mut state).is_multiple_of(4) => {
                        // An element that no claim saw, like a popup's.
                        let key = pick(&mut state);
                        set.insert(key.clone());
                        elements.push(Element::new(key, Kind::Label));
                        declared = Some(elements.len() - 1);
                    }
                    _ => {
                        let key = pick(&mut state);
                        let free = set.insert(key.clone());
                        let taken = claim(&mut keys, &mut elements, &key, digest);
                        assert_eq!(taken, free, "{key:?} at step {step} of round {round}");
                        declared = free.then(|| elements.len() - 1);
                    }
                }
            }
            // Everything the set holds is still taken, and nothing else.
            for key in &alphabet {
                let free = set.insert(key.clone());
                assert_eq!(claim(&mut keys, &mut elements, key, digest), free);
            }
            indexed += usize::from(keys.index.is_some());
            retired += usize::from(keys.retired.len() > KEYS_SCANNED);
        }
    }
    // The scopes were big enough to build a table, and to take many back.
    assert!(indexed > 300 && retired > 100, "{indexed} {retired}");
}

#[test]
fn keys_whose_hashes_are_equal_are_told_apart_by_comparing_them() {
    let all = alphabet(40);
    let mut keys = Keys::default();
    let mut elements = Vec::new();
    for key in &all {
        assert!(claim(&mut keys, &mut elements, key, |_, _| 0), "{key:?}");
    }
    for key in &all {
        assert!(!claim(&mut keys, &mut elements, key, |_, _| 0), "{key:?}");
    }
    assert_eq!(elements.len(), all.len());
}

/// Whether the next claim in a scope of `elements` that no claim saw and
/// `retired` taken back builds a table.
fn builds_a_table(elements: usize, retired: usize) -> bool {
    let all = alphabet(elements + retired + 1);
    let mut keys = Keys::default();
    let scope: Vec<Element> = all[..elements]
        .iter()
        .map(|key| Element::new(key.clone(), Kind::Label))
        .collect();
    for key in &all[elements..elements + retired] {
        keys.retire(key.clone(), elements);
    }
    assert!(keys.index.is_none());
    assert!(keys.claim(&scope, &all[elements + retired], || None));
    keys.index.is_some()
}

#[test]
fn a_table_is_built_when_the_elements_and_the_retired_keys_pass_the_limit() {
    assert!(!builds_a_table(KEYS_SCANNED, 0));
    assert!(builds_a_table(KEYS_SCANNED + 1, 0));
    assert!(!builds_a_table(0, KEYS_SCANNED));
    assert!(builds_a_table(0, KEYS_SCANNED + 1));
    assert!(!builds_a_table(3, KEYS_SCANNED - 3));
    assert!(builds_a_table(3, KEYS_SCANNED - 2));
    assert!(builds_a_table(2, 100));
}

/// Declares one widget with `declare` and compares the element it added
/// with the one `Element::new` gives for the same key and kind once
/// `sets` has written what the widget sets: every other field is its
/// default. `children` is the kind and text of the elements the widget
/// holds, `handled` whether it was given a handler, and `seen` how many
/// elements the declaration had before.
fn declared_as(
    ui: &mut Ui<'_>,
    seen: &mut u32,
    (kind, children, handled): (Kind, &[(Kind, &str)], bool),
    sets: impl FnOnce(&mut Element),
    declare: impl FnOnce(&mut Ui<'_>),
) {
    let handler = ui.handlers.len() as u32;
    declare(ui);
    // A widget is counted after what it holds.
    let before = *seen;
    *seen += children.len() as u32 + 1;
    let element = ui.elements.last().unwrap();
    let mut want = Element::new(element.key.clone(), kind);
    want.handler = handled.then_some(handler);
    want.seq = *seen;
    sets(&mut want);
    want.enabled &= ui.enabled;
    let which = format!("{kind:?} with the scope enabled: {}", ui.enabled);
    assert_eq!(element.handler, want.handler, "{which}");
    assert_eq!(element.seq, want.seq, "{which}");
    assert_eq!(element.key, want.key, "{which}");
    assert_eq!(element.kind, want.kind, "{which}");
    assert_eq!(element.text, want.text, "{which}");
    assert_eq!(element.style, want.style, "{which}");
    assert_eq!(element.enabled, want.enabled, "{which}");
    let held: Vec<_> = element
        .children
        .iter()
        .map(|child| (child.kind, child.text.as_str(), child.seq))
        .collect();
    let want_held: Vec<_> = children
        .iter()
        .zip(before + 1..)
        .map(|((kind, text), seq)| (*kind, *text, seq))
        .collect();
    assert_eq!(held, want_held, "{which}");
    assert_eq!(element.field, want.field, "{which}");
    assert_eq!(element.custom, want.custom, "{which}");
    assert_eq!(element.tooltip, want.tooltip, "{which}");
    assert_eq!(element.control, want.control, "{which}");
}

/// One of each widget that is built in one of the five builders.
fn declare_every_builder(ui: &mut Ui<'_>) {
    let own = Style::default().width(Length::Px(300.0)).gap(3.0);
    let mut seen = 0;
    let seen = &mut seen;
    declare_labels_buttons_and_links(ui, &own, seen);
    declare_fields(ui, seen);
    declare_containers(ui, &own, seen);
}

/// The labels, buttons and links of [`declare_every_builder`].
fn declare_labels_buttons_and_links(ui: &mut Ui<'_>, own: &Style, seen: &mut u32) {
    declared_as(
        ui,
        seen,
        (Kind::Label, &[], false),
        |want| want.text = "plain".into(),
        |ui| ui.label("plain"),
    );
    declared_as(
        ui,
        seen,
        (Kind::Label, &[], false),
        |want| {
            want.text = "styled".into();
            want.style = own.clone();
        },
        |ui| ui.label(Label::new("styled").style(own.clone())),
    );
    declared_as(
        ui,
        seen,
        (Kind::Label, &[], false),
        |want| {
            want.text = "selectable".into();
            want.control = Control::SelectableText;
        },
        |ui| ui.label(Label::new("selectable").selectable()),
    );
    declared_as(
        ui,
        seen,
        (Kind::Button, &[], false),
        |want| {
            want.text = "Save".into();
            want.style = Style::button();
        },
        |ui| {
            ui.button("Save");
        },
    );
    declared_as(
        ui,
        seen,
        (Kind::Button, &[], true),
        |want| {
            want.text = "Send".into();
            want.style = own.clone();
        },
        |ui| {
            ui.button(Button::new("Send").style(own.clone()).on_click(()));
        },
    );
    declared_as(
        ui,
        seen,
        (Kind::Button, &[], false),
        |want| {
            want.text = "Off".into();
            want.style = Style::button();
            want.enabled = false;
        },
        |ui| {
            ui.button(Button::new("Off").enabled(false));
        },
    );
    declared_as(
        ui,
        seen,
        (Kind::Link, &[], false),
        |want| {
            want.text = "Docs".into();
            want.style = Style {
                padding: 3.0,
                radius: 3.0,
                wrap: TextWrap::None,
                ..Style::default()
            };
        },
        |ui| {
            ui.link("Docs");
        },
    );
    declared_as(
        ui,
        seen,
        (Kind::Link, &[], false),
        |want| {
            want.text = "Gone".into();
            want.style = Style {
                wrap: TextWrap::None,
                ..own.clone()
            };
            want.enabled = false;
        },
        |ui| {
            ui.link(Link::new("Gone").style(own.clone()).enabled(false));
        },
    );
}

/// The checkbox and the text input of [`declare_every_builder`].
fn declare_fields(ui: &mut Ui<'_>, seen: &mut u32) {
    // The checkbox of a property grid shows no text and has no handler.
    declared_as(
        ui,
        seen,
        (Kind::Widget, &[], false),
        |want| {
            want.text = "shown".into();
            want.style = Style::toggle();
            want.control = crate::widgets::checkbox::control("Named".into(), false);
        },
        |ui| {
            ui.checkbox_shown("Named", "shown", false, None);
        },
    );
    declared_as(
        ui,
        seen,
        (Kind::TextInput, &[], true),
        |want| {
            want.style = Style {
                wrap: TextWrap::None,
                ..Ui::<()>::field_style()
            };
            want.control = Control::TextInput {
                label: "Name".into(),
                value: "ada".into(),
                placeholder: String::new(),
                number: None,
                suggestions: None,
                draft: false,
                commit: false,
                password: false,
            };
        },
        |ui| {
            ui.text_input("Name", "ada", |_| ());
        },
    );
}

/// The containers of [`declare_every_builder`].
fn declare_containers(ui: &mut Ui<'_>, own: &Style, seen: &mut u32) {
    declared_as(
        ui,
        seen,
        (Kind::Row, &[(Kind::Label, "a"), (Kind::Label, "b")], false),
        |want| want.style = own.clone(),
        |ui| {
            ui.row(own.clone(), |ui| {
                ui.label("a");
                ui.label("b");
            });
        },
    );
    declared_as(
        ui,
        seen,
        (Kind::Column, &[(Kind::Label, "c")], false),
        |want| want.style = own.clone(),
        |ui| ui.column(own.clone(), |ui| ui.label("c")),
    );
    declared_as(
        ui,
        seen,
        (Kind::Container, &[], false),
        |_| {},
        |ui| ui.container(Style::default(), |_| {}),
    );
    declared_as(
        ui,
        seen,
        (Kind::Scroll, &[(Kind::Label, "d")], false),
        |want| want.style = own.clone(),
        |ui| ui.scroll(own.clone(), |ui| ui.label("d")),
    );
}

// A widget left out for its key is not in the list and is not counted,
// and what is declared after it is the one the calls that follow reach.
#[test]
fn a_duplicate_is_left_out_and_the_calls_after_it_reach_the_next_widget() {
    let mut context = Context::new();
    context.set_misuse_panics(false);
    let stats = context.run(Size::new(400.0, 400.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("a", |ui| ui.label("first"));
        assert_eq!(ui.declared, Some(0));
        ui.keyed("a", |ui| ui.label("again"));
        assert_eq!(ui.declared, None);
        assert!(ui.declared().is_none());
        assert_eq!(ui.elements.len(), 1);
        // There is nothing to give a handler or a control to.
        ui.set_handler(Handler::Message(()));
        ui.set_control(Control::SelectableText);
        assert!(ui.handlers.is_empty());
        assert_eq!(ui.elements[0].handler, None);
        assert_eq!(ui.elements[0].control, Control::None);
        assert!(ui.take_declared().is_none());

        ui.keyed("b", |ui| ui.label("second"));
        assert_eq!(ui.declared, Some(1));
        assert_eq!(ui.elements.len(), 2);
        assert_eq!(ui.elements[1].text, "second");
        // The duplicate was not counted.
        assert_eq!((ui.elements[0].seq, ui.elements[1].seq), (1, 2));
        ui.set_handler(Handler::Message(()));
        ui.set_control(Control::SelectableText);
        assert_eq!(ui.elements[0].handler, None);
        assert_eq!(ui.elements[0].control, Control::None);
        assert_eq!(ui.elements[1].handler, Some(0));
        assert_eq!(ui.elements[1].control, Control::SelectableText);

        let taken = ui.take_declared().unwrap();
        assert_eq!(taken.text, "second");
        assert_eq!(ui.elements.len(), 1);
        assert_eq!(ui.elements[0].text, "first");
        assert!(ui.declared.is_none());
    });
    assert_eq!(stats.elements, 2);
}

#[test]
fn the_builders_that_write_every_field_give_the_base_element_with_what_they_set() {
    for scope in [None, Some(true), Some(false)] {
        let mut context = Context::new();
        context.run(
            Size::new(400.0, 4000.0),
            &mut MonospaceMeasurer,
            |ui| match scope {
                None => declare_every_builder(ui),
                Some(enabled) => ui.enabled(enabled, declare_every_builder),
            },
        );
    }
}

#[test]
fn a_default_button_and_link_are_enabled_like_new_ones() {
    assert!(Button::<()>::default().enabled);
    assert!(Link::<()>::default().enabled);
}
