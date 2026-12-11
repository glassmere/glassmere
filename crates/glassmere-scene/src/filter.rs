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
