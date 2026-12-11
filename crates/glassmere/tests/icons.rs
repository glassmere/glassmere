//! The built-in icons: every one decodes, is a 24 by 24 vector drawing with
//! something in it, is the same icon each time it is asked for, and has a
//! name of its own.
#![cfg(feature = "images")]

use glassmere::{Size, icons};
use std::collections::HashSet;

#[test]
fn every_icon_decodes_and_draws_something() {
    for (name, icon) in icons::ALL {
        let image = icon().image().clone();
        assert!(image.is_vector(), "{name}");
        assert_eq!(image.size(), Size::new(24.0, 24.0), "{name}");
        let pixels = image.vector().unwrap().rasterize(24, 24);
        let inked = pixels.chunks(4).filter(|pixel| pixel[3] > 0).count();
        assert!(inked > 10, "{name} draws {inked} pixels");
    }
}

#[test]
fn an_icon_is_the_same_icon_every_time() {
    assert_eq!(icons::save(), icons::save());
    assert_ne!(icons::save(), icons::open_folder());
}

#[test]
fn the_names_are_unique() {
    let names: HashSet<_> = icons::ALL.iter().map(|(name, _)| *name).collect();
    assert_eq!(names.len(), icons::ALL.len());
    assert_eq!(icons::ALL.len(), 83);
}
