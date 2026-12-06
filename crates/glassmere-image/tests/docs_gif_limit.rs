//! Pins what `docs/styling.md` says about the size of a decoded animation: the frames of a
//! 480 by 270 GIF add up to 32 MiB at 64 of them, so 64 frames are kept and 65 are not.
use glassmere_image::decode;
use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, Frame, Rgba, RgbaImage};

fn gif(frames: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = GifEncoder::new(&mut bytes);
    encoder.set_repeat(Repeat::Infinite).unwrap();
    for index in 0..frames {
        let shade = (index * 3) as u8;
        let picture = RgbaImage::from_pixel(480, 270, Rgba([shade, 0, 255 - shade, 255]));
        let delay = Delay::from_numer_denom_ms(100, 1);
        encoder
            .encode_frame(Frame::from_parts(picture, 0, 0, delay))
            .unwrap();
    }
    drop(encoder);
    bytes
}

#[test]
fn a_480_by_270_gif_keeps_64_frames_and_not_65() {
    let kept = decode(&gif(64)).unwrap();
    assert_eq!(kept.frames().len(), 64);
    let too_long = decode(&gif(65)).unwrap();
    assert!(
        too_long.frames().is_empty(),
        "shown as its first frame, a still image"
    );
    assert_eq!(too_long.size(), kept.size());
}
