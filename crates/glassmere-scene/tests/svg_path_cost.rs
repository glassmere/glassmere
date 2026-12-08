//! Reading SVG path data costs time in proportion to its length, also for a
//! path of many arcs.
//!
//! Sixteen times the arcs take about sixteen times as long when the reading is
//! linear and 256 times as long when it is quadratic, so the test allows 64: a
//! factor of four either way, which a busy machine does not reach. The fastest
//! of three readings of each size is compared.
use glassmere_scene::Path;
use std::time::{Duration, Instant};

fn fastest(arcs: usize) -> Duration {
    let data = format!("M0 0{}", "a1 1 0 0 1 1 0".repeat(arcs));
    (0..3)
        .map(|_| {
            let started = Instant::now();
            std::hint::black_box(Path::from_svg_data(&data).unwrap());
            started.elapsed()
        })
        .min()
        .unwrap()
}

#[test]
fn a_path_of_many_arcs_is_read_in_linear_time() {
    let (small, large) = (fastest(2_000), fastest(32_000));
    // A floor under the small time, so that a reading too quick to measure
    // does not make the ratio meaningless.
    let floor = small.max(Duration::from_micros(200));
    assert!(
        large < 64 * floor,
        "2,000 arcs took {small:?} and 32,000 arcs took {large:?}"
    );
}
