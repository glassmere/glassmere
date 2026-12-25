//! Pins the digits `NumberOptions` shows when `decimals` is not set: the
//! fewest that write the step, and nine for a step that needs more or is
//! below 1e-9, never none for a step that is not zero.

use glassmere_core::NumberOptions;

fn shown(step: f64) -> String {
    NumberOptions::default().step(step).format(1.0)
}

#[test]
fn the_digits_are_the_fewest_that_write_the_step() {
    assert_eq!(shown(0.5), "1.0");
    assert_eq!(shown(0.25), "1.00");
    assert_eq!(shown(1e-3), "1.000");
    assert_eq!(shown(1.0), "1");
    assert_eq!(shown(2.5), "1.0");
    assert_eq!(shown(-0.5), "1.0");
}

#[test]
fn a_step_at_the_ninth_digit_or_below_shows_nine_digits() {
    assert_eq!(shown(1e-9), "1.000000000");
    assert_eq!(shown(1e-10), "1.000000000");
    assert_eq!(shown(3e-12), "1.000000000");
    assert_eq!(shown(1.0 / 3.0), "1.000000000");
    assert_eq!(shown(1.5e-9), "1.000000000");
    assert_eq!(shown(1e-300), "1.000000000");
}

#[test]
fn a_step_of_zero_shows_no_digits_and_explicit_decimals_win() {
    assert_eq!(shown(0.0), "1");
    assert_eq!(
        NumberOptions::default().step(1e-10).decimals(2).format(1.0),
        "1.00"
    );
    assert_eq!(
        NumberOptions::default().step(0.5).decimals(0).format(1.25),
        "1"
    );
}

#[test]
fn a_step_below_the_ninth_digit_shows_what_the_value_holds_to_nine_digits() {
    let options = NumberOptions::default().step(1e-10);
    assert_eq!(options.format(0.123456789), "0.123456789");
    assert_eq!(options.format(0.1234567891234), "0.123456789");
}

#[test]
fn constrain_rounds_to_nine_decimal_places_before_it_clamps() {
    let free = NumberOptions::default().step(0.0);
    assert_eq!(free.constrain(0.1234567891234), 0.123456789);
    assert_eq!(free.constrain(0.1234567896), 0.12345679);
    let capped = NumberOptions::default().step(0.0).range(0.0, 0.1234567894);
    assert_eq!(capped.constrain(5.0), 0.1234567894);
}

#[test]
fn more_decimals_than_a_number_can_use_are_cut_to_a_hundred_and_never_panic() {
    // `format!` itself stops at 65535 digits; markup reads `decimals: 1 / 0`
    // as `usize::MAX`.
    for decimals in [101, 65_536, usize::MAX] {
        let shown = NumberOptions::default().decimals(decimals).format(1.5);
        assert_eq!(shown.len(), "1.".len() + 100, "{decimals}");
        assert!(shown.starts_with("1.5000"), "{decimals}");
    }
    let hundred = NumberOptions::default().decimals(100).format(1.5);
    assert_eq!(hundred.len(), "1.".len() + 100);
}

#[test]
fn an_infinite_step_snaps_nothing() {
    let options = NumberOptions::default().step(f64::INFINITY);
    assert_eq!(options.constrain(5.0), 5.0);
}

#[test]
fn a_slider_value_without_a_step_is_only_clamped() {
    for step in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let value = glassmere_core::kernel::slider_value(5.0, 0.0, 10.0, step);
        assert_eq!(value, 5.0, "{step}");
    }
}

#[test]
fn a_bound_of_a_range_that_is_not_a_number_leaves_that_side_open() {
    let options = NumberOptions::default().range(0.0, f64::NAN);
    assert_eq!(options.constrain(5.0), 5.0);
}

#[test]
fn a_caption_keeps_the_fraction_of_a_large_value_and_drops_rounding_errors() {
    use glassmere_core::kernel::step_decimals;

    assert_eq!(step_decimals(1_234_567.5), 1);
    // The middle of -0.3 to 0.3 in steps of 0.1, and 10.1 reached from -100
    // in steps of 0.1 from an `f32`.
    assert_eq!(step_decimals(5.55e-17), 0);
    assert_eq!(step_decimals(-5.55e-17), 0);
    assert_eq!(step_decimals(10.100_001_6), 1);
    // A small step is not written as 0: it has its decimals, up to the six.
    for step in [1e-6, 1e-7, 2.5e-7] {
        assert_eq!(step_decimals(step), 6, "{step}");
    }
    // Below any step there is only the rounding error.
    assert_eq!(step_decimals(1e-12), 0);
    assert_eq!(step_decimals(1e-300), 0);
    for (step, decimals) in [(0.0, 0), (1.0, 0), (25.0, 0), (0.05, 2), (1.0 / 3.0, 6)] {
        assert_eq!(step_decimals(step), decimals, "{step}");
    }
    assert_eq!(step_decimals(f64::from(0.1_f32)), 1);
    assert_eq!(step_decimals(f64::from(1000.1_f32)), 1);
}
