//! Pins that `decode` composites each frame of an animated GIF onto the whole
//! picture: the second frame covers a corner, and keeps the first frame's
//! pixels elsewhere.
use glassmere_image::decode;

/// LZW data for `count` (at most two) pixels of palette index 1 with a minimum
/// code size of 2: a clear code, the pixels as literals, an end code, each in
/// three bits.
fn lzw_ones(count: usize) -> Vec<u8> {
    let mut codes = vec![4u32];
    codes.extend(std::iter::repeat_n(1, count));
    codes.push(5);
    let (mut bits, mut used, mut out) = (0u32, 0, Vec::new());
    for code in codes {
        bits |= code << used;
        used += 3;
        while used >= 8 {
            out.push((bits & 0xff) as u8);
            bits >>= 8;
            used -= 8;
        }
    }
    if used > 0 {
        out.push(bits as u8);
    }
    out
}

fn frame(bytes: &mut Vec<u8>, left: u16, top: u16, delay_cs: u16) {
    // Graphic control: do not dispose, no transparency.
    bytes.extend([0x21, 0xF9, 4, 0b0000_0100]);
    bytes.extend(delay_cs.to_le_bytes());
    bytes.extend([0, 0]);
    bytes.push(0x2C);
    for value in [left, top, 2, 1] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.push(0);
    bytes.push(2);
    let data = lzw_ones(2);
    bytes.push(data.len() as u8);
    bytes.extend(data);
    bytes.push(0);
}

#[test]
fn gif_frames_are_composited_to_the_full_picture() {
    let mut bytes = b"GIF89a".to_vec();
    bytes.extend(4u16.to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    // A global colour table of two colours; index 1 is red.
    bytes.extend([0b1000_0000, 0, 0]);
    bytes.extend([0, 0, 0, 255, 0, 0]);
    frame(&mut bytes, 0, 0, 20);
    frame(&mut bytes, 2, 1, 20);
    bytes.push(0x3B);
    let image = decode(&bytes).unwrap();
    let frames = image.frames();
    assert_eq!(frames.len(), 2);
    for frame in frames {
        assert_eq!(frame.image.size(), glassmere_scene::Size::new(4.0, 2.0));
    }
    let pixel = |index: usize, x: usize, y: usize| {
        let (_, _, data) = frames[index].image.pixels().unwrap();
        data[4 * (y * 4 + x)..4 * (y * 4 + x) + 4].to_vec()
    };
    // Frame 0 paints only its corner; frame 1 still has it.
    assert_eq!(pixel(0, 0, 0), [255, 0, 0, 255]);
    assert_eq!(pixel(0, 3, 1)[3], 0);
    assert_eq!(pixel(1, 0, 0), [255, 0, 0, 255]);
    assert_eq!(pixel(1, 3, 1), [255, 0, 0, 255]);
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk = (data.len() as u32).to_be_bytes().to_vec();
    chunk.extend(kind);
    chunk.extend(data);
    chunk.extend(crc32(&chunk[4..]).to_be_bytes());
    chunk
}

/// The IHDR and the joined IDAT data of a PNG of one colour.
fn png_parts(width: u32, height: u32, color: [u8; 4]) -> (Vec<u8>, Vec<u8>) {
    use image::{ImageFormat, Rgba, RgbaImage};
    let mut file = Vec::new();
    RgbaImage::from_pixel(width, height, Rgba(color))
        .write_to(&mut std::io::Cursor::new(&mut file), ImageFormat::Png)
        .unwrap();
    let (mut header, mut data, mut at) = (Vec::new(), Vec::new(), 8);
    while at < file.len() {
        let length = u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        let body = &file[at + 8..at + 8 + length];
        match &file[at + 4..at + 8] {
            b"IHDR" => header = body.to_vec(),
            b"IDAT" => data.extend(body),
            _ => {}
        }
        at += length + 12;
    }
    (header, data)
}

#[test]
fn apng_frames_are_composited_to_the_full_picture() {
    let (header, red) = png_parts(4, 4, [255, 0, 0, 255]);
    let (_, blue) = png_parts(2, 2, [0, 0, 255, 255]);
    let mut bytes = vec![137, 80, 78, 71, 13, 10, 26, 10];
    bytes.extend(png_chunk(b"IHDR", &header));
    bytes.extend(png_chunk(b"acTL", &[0, 0, 0, 2, 0, 0, 0, 0]));
    let control = |sequence: u32, width: u32, height: u32, x: u32, y: u32| {
        let mut control = sequence.to_be_bytes().to_vec();
        for value in [width, height, x, y] {
            control.extend(value.to_be_bytes());
        }
        // 50 ms, do not dispose, replace what is under the frame.
        control.extend([0, 50, 0x03, 0xE8, 0, 0]);
        png_chunk(b"fcTL", &control)
    };
    bytes.extend(control(0, 4, 4, 0, 0));
    bytes.extend(png_chunk(b"IDAT", &red));
    bytes.extend(control(1, 2, 2, 2, 2));
    let mut frame = 2u32.to_be_bytes().to_vec();
    frame.extend(blue);
    bytes.extend(png_chunk(b"fdAT", &frame));
    bytes.extend(png_chunk(b"IEND", &[]));
    let image = decode(&bytes).unwrap();
    let frames = image.frames();
    assert_eq!(frames.len(), 2);
    let pixel = |x: usize, y: usize| {
        let (width, _, data) = frames[1].image.pixels().unwrap();
        assert_eq!(width, 4);
        data[4 * (y * 4 + x)..4 * (y * 4 + x) + 4].to_vec()
    };
    assert_eq!(pixel(0, 0), [255, 0, 0, 255]);
    assert_eq!(pixel(3, 3), [0, 0, 255, 255]);
}
