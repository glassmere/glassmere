//! Filtering a photo down and converting its translucent texels, as the CPU and
//! GPU renderers both do it. Not part of the public API.

use crate::Color;
use alloc::vec;
use alloc::vec::Vec;
use core::array;

/// `side` halved, rounding up, for as long as the result still covers `drawn`
/// pixels: what is left is under twice what is drawn.
#[must_use]
pub fn halved_side(mut side: u32, drawn: f32) -> u32 {
    while side > 1 && side.div_ceil(2) as f32 >= drawn {
        side = side.div_ceil(2);
    }
    side
}

/// A linear light as the byte of its sRGB encoding.
#[must_use]
pub fn encoded(linear: f32) -> u8 {
    let encoded = if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0).round() as u8
}

/// Linear light of each sRGB byte, in 12 bits.
#[must_use]
pub fn decode_table() -> [u16; 256] {
    array::from_fn(|byte| (Color(byte as u8, 0, 0, 255).linear()[0] * 4095.0).round() as u16)
}

/// The sRGB byte of each 12-bit linear light.
#[must_use]
pub fn encode_table() -> [u8; 4096] {
    array::from_fn(|light| encoded(light as f32 / 4095.0))
}

/// What filtering reads: each renderer's own tables, which convert a
/// translucent texel with their own precision.
pub trait Srgb {
    /// `decode_table`.
    fn decode(&self) -> &[u16; 256];
    /// `encode_table`.
    fn encode(&self) -> &[u8; 4096];
    /// A colour channel of a texel with `alpha`, neither 0 nor 255, as it is
    /// stored once premultiplied: straight, in linear light under the alpha,
    /// sRGB-encoded again.
    fn premultiplied(&self, channel: u8, alpha: u8) -> u8;
}

/// What a translucent texel's colour channel is converted to, for every
/// channel and alpha that has come up. The result depends on those two bytes
/// alone, and a photo has a few distinct ones among millions of texels.
#[derive(Default)]
pub struct Premultiply {
    /// By `alpha << 8 | channel`; empty until the first conversion.
    bytes: Vec<u16>,
    /// How many conversions were worked out rather than looked up.
    pub evaluated: usize,
}

/// A slot of `Premultiply` that has not been worked out. No converted byte is
/// as large.
const UNKNOWN: u16 = u16::MAX;

impl Premultiply {
    /// Nothing worked out yet, and nothing allocated.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            bytes: Vec::new(),
            evaluated: 0,
        }
    }

    /// `Srgb::premultiplied`, worked out once for each channel and alpha.
    /// `alpha` is neither 0 nor 255: those texels need no conversion and are
    /// not asked about.
    #[inline]
    pub fn convert(&mut self, channel: u8, alpha: u8, tables: &impl Srgb) -> u8 {
        debug_assert!(!matches!(alpha, 0 | 255));
        if self.bytes.is_empty() {
            self.bytes = vec![UNKNOWN; 1 << 16];
        }
        let slot = &mut self.bytes[usize::from(alpha) << 8 | usize::from(channel)];
        if *slot == UNKNOWN {
            *slot = u16::from(tables.premultiplied(channel, alpha));
            self.evaluated += 1;
        }
        *slot as u8
    }
}

/// A box filter over `src`, `width` by `height` premultiplied texels, that
/// halves the flagged axes in linear light: a texel's colour is sRGB-encoded
/// and its alpha is not. Odd trailing rows and columns repeat their last
/// texel. With `premultiply`, translucent texels are converted as they are
/// read, which is the conversion of the whole image before filtering without
/// a copy of it. `halved` holds the result: `width` and `height`, halved as
/// flagged and rounded up.
pub fn halve<T: Srgb>(
    src: &[u8],
    width: u32,
    height: u32,
    axes: [bool; 2],
    premultiply: Option<&mut Premultiply>,
    tables: &T,
    halved: &mut [u8],
) {
    let (columns, rows) = (width as usize, height as usize);
    match axes {
        [true, true] => halve_into::<T, 2, 2>(src, columns, rows, premultiply, tables, halved),
        [true, false] => halve_into::<T, 2, 1>(src, columns, rows, premultiply, tables, halved),
        [false, true] => halve_into::<T, 1, 2>(src, columns, rows, premultiply, tables, halved),
        [false, false] => halve_into::<T, 1, 1>(src, columns, rows, premultiply, tables, halved),
    }
}

/// `halve` for `ACROSS` by `DOWN` texels to one.
fn halve_into<T: Srgb, const ACROSS: usize, const DOWN: usize>(
    src: &[u8],
    columns: usize,
    rows: usize,
    premultiply: Option<&mut Premultiply>,
    tables: &T,
    halved: &mut [u8],
) {
    // Opaque and clear texels are read as they are, which is most of them.
    let plain = |texel: &[u8]| {
        let decode = tables.decode();
        [
            decode[usize::from(texel[0])],
            decode[usize::from(texel[1])],
            decode[usize::from(texel[2])],
            u16::from(texel[3]),
        ]
    };
    match premultiply {
        None => sum_taps::<T, ACROSS, DOWN>(src, columns, rows, plain, tables, halved),
        Some(premultiply) => {
            let converting = |texel: &[u8]| {
                let alpha = texel[3];
                if matches!(alpha, 0 | 255) {
                    return plain(texel);
                }
                let decode = tables.decode();
                [
                    decode[usize::from(premultiply.convert(texel[0], alpha, tables))],
                    decode[usize::from(premultiply.convert(texel[1], alpha, tables))],
                    decode[usize::from(premultiply.convert(texel[2], alpha, tables))],
                    u16::from(alpha),
                ]
            };
            sum_taps::<T, ACROSS, DOWN>(src, columns, rows, converting, tables, halved);
        }
    }
}

/// The mean of the `ACROSS` by `DOWN` texels under each texel of `halved`,
/// `light` being a texel's linear colour in 12 bits and its alpha.
fn sum_taps<T: Srgb, const ACROSS: usize, const DOWN: usize>(
    src: &[u8],
    columns: usize,
    rows: usize,
    mut light: impl FnMut(&[u8]) -> [u16; 4],
    tables: &T,
    halved: &mut [u8],
) {
    let encode = tables.encode();
    let taps = (ACROSS * DOWN) as u32;
    let mean = |total: u32| ((total + taps / 2) / taps) as usize;
    let stride = columns * 4;
    let row = columns.div_ceil(ACROSS) * 4;
    for (y, line) in halved.chunks_exact_mut(row).enumerate() {
        // Past the last row, the last row again.
        let lines: [&[u8]; DOWN] = array::from_fn(|dy| {
            let at = (DOWN * y + dy).min(rows - 1);
            &src[at * stride..][..stride]
        });
        for (x, pixel) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let mut sum = [0u32; 4];
            for line in lines {
                for dx in 0..ACROSS {
                    let at = (ACROSS * x + dx).min(columns - 1) * 4;
                    for (total, value) in sum.iter_mut().zip(light(&line[at..][..4])) {
                        *total += u32::from(value);
                    }
                }
            }
            for (channel, total) in pixel[..3].iter_mut().zip(sum) {
                *channel = encode[mean(total)];
            }
            pixel[3] = mean(sum[3]) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tables of the real conversions, and a premultiplication that is easy to
    /// check by hand: the channel scaled by the alpha.
    struct Tables {
        decode: [u16; 256],
        encode: [u8; 4096],
    }

    impl Tables {
        fn new() -> Self {
            Self {
                decode: decode_table(),
                encode: encode_table(),
            }
        }
    }

    impl Srgb for Tables {
        fn decode(&self) -> &[u16; 256] {
            &self.decode
        }

        fn encode(&self) -> &[u8; 4096] {
            &self.encode
        }

        fn premultiplied(&self, channel: u8, alpha: u8) -> u8 {
            (u32::from(channel) * u32::from(alpha) / 255) as u8
        }
    }

    #[test]
    fn a_side_is_halved_while_it_still_covers_what_is_drawn() {
        // Rounding up each time, stopping before the result is under `drawn`.
        assert_eq!(halved_side(100, 30.0), 50);
        assert_eq!(halved_side(100, 25.0), 25);
        assert_eq!(halved_side(100, 25.5), 50);
        assert_eq!(halved_side(7, 3.0), 4);
        assert_eq!(halved_side(5, 1.0), 1);
        // Never below one, however little is drawn.
        assert_eq!(halved_side(1, 0.0), 1);
        assert_eq!(halved_side(1000, 0.0), 1);
        // Drawn at least as large: nothing to halve.
        assert_eq!(halved_side(10, 10.0), 10);
        assert_eq!(halved_side(10, 100.0), 10);
        // Nothing is known about a drawn size that is not a number.
        assert_eq!(halved_side(100, f32::NAN), 100);
    }

    #[test]
    fn a_linear_light_is_encoded_to_the_byte_of_its_srgb() {
        assert_eq!(encoded(0.0), 0);
        assert_eq!(encoded(1.0), 255);
        // Half the light is a lot brighter than half the byte.
        assert_eq!(encoded(0.5), 188);
        // Both sides of the knee of the curve: the linear part and the power.
        assert_eq!(encoded(0.003_130_8), 10);
        assert_eq!(encoded(0.003_2), 11);
        assert_eq!(encoded(0.2), 124);
        // Out of range stays in the byte.
        assert_eq!(encoded(-1.0), 0);
        assert_eq!(encoded(4.0), 255);
        assert_eq!(encoded(f32::NAN), 0);
    }

    #[test]
    fn the_tables_decode_and_encode_every_byte_and_light() {
        let (decode, encode) = (decode_table(), encode_table());
        assert_eq!((decode[0], decode[255]), (0, 4095));
        assert_eq!((encode[0], encode[4095]), (0, 255));
        // 128 is 21.6% of the light.
        assert_eq!(decode[128], 884);
        assert!(decode.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(encode.windows(2).all(|pair| pair[0] <= pair[1]));
        // 12 bits tell all 256 bytes apart: decoding and encoding loses nothing.
        for byte in 0..=255u8 {
            assert_eq!(encode[usize::from(decode[usize::from(byte)])], byte);
        }
    }

    #[test]
    fn a_conversion_is_worked_out_once_for_each_channel_and_alpha() {
        let (tables, mut premultiply) = (Tables::new(), Premultiply::new());
        assert_eq!(premultiply.convert(200, 128, &tables), 100);
        assert_eq!(premultiply.evaluated, 1);
        assert_eq!(premultiply.convert(200, 128, &tables), 100);
        assert_eq!(premultiply.evaluated, 1);
        // The other way round is another conversion, not the same slot.
        assert_eq!(premultiply.convert(128, 200, &tables), 100);
        assert_eq!(premultiply.convert(100, 200, &tables), 78);
        assert_eq!(premultiply.convert(200, 100, &tables), 78);
        assert_eq!(premultiply.evaluated, 4);
        // A result of 0 is a result, not a slot still to work out.
        assert_eq!(premultiply.convert(0, 77, &tables), 0);
        assert_eq!(premultiply.convert(0, 77, &tables), 0);
        assert_eq!(premultiply.evaluated, 5);
        // The largest channel and alpha are in range of the table.
        assert_eq!(premultiply.convert(255, 254, &tables), 254);
        assert_eq!(premultiply.convert(255, 1, &tables), 1);
        assert_eq!(premultiply.evaluated, 7);
        // Every pair has a slot of its own, and gets what the tables say.
        let mut all = Premultiply::new();
        for _ in 0..2 {
            for alpha in 1..=254 {
                for channel in 0..=255 {
                    let expected = tables.premultiplied(channel, alpha);
                    assert_eq!(all.convert(channel, alpha, &tables), expected);
                }
            }
        }
        assert_eq!(all.evaluated, 254 * 256);
    }

    /// `halve` into a buffer of the size it comes to.
    fn halved(
        src: &[u8],
        (width, height): (u32, u32),
        axes: [bool; 2],
        premultiply: Option<&mut Premultiply>,
    ) -> Vec<u8> {
        let columns = if axes[0] { width.div_ceil(2) } else { width };
        let rows = if axes[1] { height.div_ceil(2) } else { height };
        let mut out = vec![0xEE; (columns * rows * 4) as usize];
        halve(
            src,
            width,
            height,
            axes,
            premultiply,
            &Tables::new(),
            &mut out,
        );
        out
    }

    const BLACK: [u8; 4] = [0, 0, 0, 255];
    const WHITE: [u8; 4] = [255, 255, 255, 255];
    const RED: [u8; 4] = [255, 0, 0, 255];
    const CLEAR: [u8; 4] = [0, 0, 0, 0];

    fn texels(texels: &[[u8; 4]]) -> Vec<u8> {
        texels.concat()
    }

    #[test]
    fn halving_averages_light_and_not_the_bytes() {
        // Black and white, half each: half the light, which is byte 188.
        let src = texels(&[BLACK, WHITE, WHITE, BLACK]);
        assert_eq!(
            halved(&src, (2, 2), [true, true], None),
            [188, 188, 188, 255]
        );
        // The alpha is not light: it is the plain mean, rounded to nearest.
        let src = texels(&[WHITE, CLEAR, CLEAR, CLEAR]);
        assert_eq!(halved(&src, (2, 2), [true, true], None)[3], 64);
        let src = texels(&[WHITE, WHITE, WHITE, CLEAR]);
        assert_eq!(halved(&src, (2, 2), [true, true], None)[3], 191);
    }

    #[test]
    fn halving_one_axis_leaves_the_other_alone() {
        // Two columns by two rows: red, white / black, white.
        let src = texels(&[RED, WHITE, BLACK, WHITE]);
        assert_eq!(
            halved(&src, (2, 2), [true, false], None),
            texels(&[[255, 188, 188, 255], [188, 188, 188, 255]]),
            "across: one texel to a row"
        );
        assert_eq!(
            halved(&src, (2, 2), [false, true], None),
            texels(&[[188, 0, 0, 255], [255, 255, 255, 255]]),
            "down: one texel to a column"
        );
        assert_eq!(
            halved(&src, (2, 2), [false, false], None),
            src,
            "neither: the same texels"
        );
    }

    #[test]
    fn an_odd_side_repeats_its_last_texel() {
        let src = texels(&[BLACK, WHITE, RED]);
        assert_eq!(
            halved(&src, (3, 1), [true, false], None),
            texels(&[[188, 188, 188, 255], RED]),
        );
        // Two rows of one column, then the third.
        let src = texels(&[WHITE, BLACK, RED]);
        assert_eq!(
            halved(&src, (1, 3), [false, true], None),
            texels(&[[188, 188, 188, 255], RED]),
        );
        // Both at once: the corner texel is alone under its block.
        let src = texels(&[BLACK, WHITE, RED, WHITE, BLACK, RED, RED, BLACK, WHITE]);
        let out = halved(&src, (3, 3), [true, true], None);
        assert_eq!(out.len(), 16);
        assert_eq!(&out[12..], WHITE);
        assert_eq!(&out[8..12], [188, 0, 0, 255], "a row of a red and a black");
        assert_eq!(&out[4..8], RED, "a column of red");
    }

    #[test]
    fn halving_converts_translucent_texels_and_only_those() {
        let tables = Tables::new();
        let src = texels(&[[200, 100, 50, 128], WHITE, CLEAR, BLACK]);
        let mut premultiply = Premultiply::new();
        let out = halved(&src, (4, 1), [false, false], Some(&mut premultiply));
        // The translucent texel went through the table of the tables; the opaque
        // and the clear one are as they were.
        let expected =
            [100, 50, 25].map(|channel| tables.encode[usize::from(tables.decode[channel])]);
        assert_eq!(out[..3], expected);
        assert_eq!(out[3], 128);
        assert_eq!(out[4..], src[4..]);
        assert_eq!(premultiply.evaluated, 3);
        // Without it the same texels are not converted.
        let plain = halved(&src, (4, 1), [false, false], None);
        assert_eq!(plain, src);
    }
}
