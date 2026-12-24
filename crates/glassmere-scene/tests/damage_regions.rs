//! The damaged regions a renderer is given.
use glassmere_scene::{Rect, add_damage};

/// Past the limit two regions are joined, and what their join covers is joined
/// with it: a renderer draws no pixel twice.
#[test]
fn no_two_damage_regions_overlap() {
    let mut seed = 12345_u64;
    let mut random = |below: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 33) % below) as f32
    };
    for _ in 0..500 {
        let mut regions = Vec::new();
        for _ in 0..12 {
            let (long, short) = (1.0 + random(200), 1.0 + random(8));
            let (width, height) = if random(2) == 0.0 {
                (short, long)
            } else {
                (long, short)
            };
            let added = Rect {
                x: random(600),
                y: random(600),
                width,
                height,
            };
            add_damage(&mut regions, added);
            assert!(regions.len() <= 8);
            for (at, region) in regions.iter().enumerate() {
                for other in &regions[at + 1..] {
                    let both = region.intersect(*other);
                    assert!(
                        both.width <= 0.0 || both.height <= 0.0,
                        "{region:?} overlaps {other:?}"
                    );
                }
            }
        }
    }
}
