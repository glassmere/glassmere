//! The guards that no file can reach in the same way twice: a decoder that
//! panics, and a size that overflows.
use super::*;
use std::io::Cursor;
use std::sync::mpsc::channel;

#[test]
fn a_panic_inside_a_decoder_is_an_error() {
    let error = guarded(|| panic!("a hostile file")).unwrap_err();
    assert!(matches!(error, ImageError::Panicked), "{error:?}");
    assert!(error.to_string().contains("panicked"), "{error}");
    // What does not panic goes through as it is.
    assert!(matches!(
        guarded(|| Err(ImageError::Empty)),
        Err(ImageError::Empty)
    ));
    assert!(guarded(|| Image::from_rgba8(1, 1, vec![0; 4]).ok_or(ImageError::Empty)).is_ok());
}

fn picture() -> Vec<u8> {
    let mut bytes = Vec::new();
    image::RgbaImage::new(3, 2)
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap();
    bytes
}

/// A decoder that panics on the bytes `hostile` and decodes the rest.
fn decoder(bytes: &[u8]) -> Result<Image, ImageError> {
    guarded(|| {
        if bytes == b"hostile" {
            panic!("a decoder bug");
        }
        decode(bytes)
    })
}

#[test]
fn the_loader_answers_the_files_after_one_that_panics_a_decoder() {
    let directory =
        std::env::temp_dir().join(format!("glassmere-image-panic-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let (bad, good) = (directory.join("hostile.png"), directory.join("good.png"));
    std::fs::write(&bad, b"hostile").unwrap();
    std::fs::write(&good, picture()).unwrap();

    let (woken, wakes) = channel();
    let loader = Loader::start(move || woken.send(()).unwrap(), decoder);
    loader.request(bad.clone());
    loader.request(good.clone());
    for _ in 0..2 {
        wakes.recv_timeout(Duration::from_secs(20)).unwrap();
    }
    let finished: Vec<_> = loader.finished().collect();
    assert_eq!(finished[0].0, bad);
    let ImageError::File { source, .. } = finished[0].1.as_ref().unwrap_err() else {
        panic!("{:?}", finished[0].1);
    };
    assert!(matches!(**source, ImageError::Panicked), "{source:?}");
    assert!(
        finished[0]
            .1
            .as_ref()
            .unwrap_err()
            .to_string()
            .contains("hostile.png")
    );
    assert_eq!(finished[1].0, good);
    assert!(finished[1].1.is_ok());
    std::fs::remove_dir_all(&directory).unwrap();
}

/// A decoder that fails with the name of the thread it ran on.
fn names_its_thread(_: &[u8]) -> Result<Image, ImageError> {
    let thread = std::thread::current();
    Err(ImageError::TooLarge(
        thread.name().unwrap_or_default().to_owned(),
    ))
}

#[test]
fn the_loader_decodes_on_a_thread_of_its_own() {
    let directory =
        std::env::temp_dir().join(format!("glassmere-image-thread-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("any.png");
    std::fs::write(&path, picture()).unwrap();

    let (woken, wakes) = channel();
    let loader = Loader::start(move || woken.send(()).unwrap(), names_its_thread);
    loader.request(path);
    wakes.recv_timeout(Duration::from_secs(20)).unwrap();
    let (_, result) = loader.finished().next().unwrap();
    let ImageError::File { source, .. } = result.unwrap_err() else {
        panic!("not a file error");
    };
    let ImageError::TooLarge(thread) = *source else {
        panic!("not the decoder's error");
    };
    assert_eq!(thread, "glassmere-image");
    assert_ne!(Some(thread.as_str()), std::thread::current().name());
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn the_animation_size_does_not_wrap_around() {
    // 2^61 pixels of 8 bytes are 2^64: counted without a carry, that is no bytes at all.
    assert!(!animation_fits(1 << 31, 1 << 30));
    // 2048 by 2048 pixels, twice over, are exactly the 32 MiB.
    assert!(animation_fits(2048, 2048));
    assert!(!animation_fits(2049, 2048));
}

#[test]
fn the_limits_are_inclusive_and_do_not_wrap() {
    // 256 MiB of RGBA is 8192 by 8192, and a byte more is not.
    assert!(fits(8192, 8192, 4));
    assert!(!fits(8192, 8193, 4));
    assert!(fits(16_384, 16_384, 1));
    assert!(!fits(16_384, 16_385, 1));
    assert!(!fits(16_385, 1, 1));
    // The side is looked at first, so what would not fit a count is not multiplied.
    assert!(!fits(u32::MAX, u32::MAX, 8));
    assert!(!fits(u32::MAX, 1, 4));
}
