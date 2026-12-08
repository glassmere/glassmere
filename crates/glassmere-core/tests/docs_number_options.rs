//! Pins what the doc comments of `NumberOptions` say about range, step,
//! decimals and suffix.

use glassmere_core::{Context, NumberOptions};

#[test]
fn the_range_is_open_by_default_and_a_max_below_the_min_is_raised_to_it() {
    let options = NumberOptions::default();
    assert_eq!(
        (options.min, options.max),
        (f64::NEG_INFINITY, f64::INFINITY)
    );
    assert_eq!(options.constrain(-1e12), -1e12);
    assert_eq!(options.constrain(1e12), 1e12);
    assert_eq!(options.constrain(1e300), 1e300);
    let options = NumberOptions::default().range(5.0, 1.0);
    assert_eq!((options.min, options.max), (5.0, 5.0));
    let options = NumberOptions::default().range(-2.0, 7.0);
    assert_eq!(
        (options.constrain(-9.0), options.constrain(9.0)),
        (-2.0, 7.0)
    );
}

#[test]
fn values_snap_to_the_step_counted_from_min_or_zero_and_a_step_of_zero_or_less_does_not() {
    let from_zero = NumberOptions::default().step(5.0);
    assert_eq!(from_zero.constrain(12.0), 10.0);
    assert_eq!(from_zero.constrain(13.0), 15.0);
    let from_min = NumberOptions::default().range(1.0, 100.0).step(5.0);
    assert_eq!(from_min.constrain(12.0), 11.0);
    assert_eq!(from_min.constrain(14.0), 16.0);
    for step in [0.0, -1.0] {
        let free = NumberOptions::default().step(step);
        assert_eq!(free.constrain(1.234), 1.234);
    }
    assert_eq!(NumberOptions::default().step(1.0).constrain(0.4), 0.0);
}

#[test]
fn without_decimals_the_digits_follow_the_step_up_to_nine() {
    let shown = |step: f64| NumberOptions::default().step(step).format(1.0);
    assert_eq!(shown(1.0), "1");
    assert_eq!(shown(0.5), "1.0");
    assert_eq!(shown(0.25), "1.00");
    assert_eq!(shown(0.001), "1.000");
    assert_eq!(shown(2.5), "1.0");
    assert_eq!(shown(1.0 / 3.0), "1.000000000");
    assert_eq!(shown(1e-12), "1.000000000");
    assert_eq!(shown(0.0), "1");
    let fixed = NumberOptions::default().step(0.25).decimals(4);
    assert_eq!(fixed.format(1.0), "1.0000");
    assert_eq!(
        NumberOptions::default().decimals(0).step(0.5).format(1.25),
        "1"
    );
}

#[test]
fn the_suffix_is_written_after_the_number_and_optional_when_typing() {
    let options = NumberOptions::default().suffix(" px").range(0.0, 100.0);
    assert_eq!(options.format(12.0), "12 px");
    let context = Context::new();
    assert_eq!(options.format_in(&context, 12.0), "12 px");
    for typed in ["12", "12 px", "12px", " 12 px "] {
        assert_eq!(options.parse(typed), Some(12.0), "{typed:?}");
        assert_eq!(options.parse_in(&context, typed), Some(12.0), "{typed:?}");
    }
    assert_eq!(options.parse("12 em"), None);
}
