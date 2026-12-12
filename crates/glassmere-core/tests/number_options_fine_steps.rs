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
