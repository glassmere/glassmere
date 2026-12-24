//! The tables between sRGB bytes and linear light, and the blend every draw
//! ends in. Apart from the renderer because the photo filter uses them too.
use glassmere_scene::filter::{Srgb, decode_table, encode_table};

/// sRGB bytes to linear light and back. Blending happens in between, because
/// that is where the GPU does it: mixed in sRGB space, a translucent fill over
/// a dark page comes out visibly darker.
pub(crate) struct Gamma {
    /// 0..=255 to 0..=4095.
    pub(crate) linear: [u16; 256],
    pub(crate) back: [u8; 4096],
}

impl Gamma {
    pub(crate) fn new() -> Self {
        Self {
            linear: decode_table(),
            back: encode_table(),
        }
    }

    /// A straight sRGB colour under `alpha` (0..=255), premultiplied in linear
    /// light: what `over` lays down.
    #[inline]
    pub(crate) fn light(&self, rgb: [u8; 3], alpha: u32) -> [u32; 3] {
        rgb.map(|channel| (u32::from(self.linear[usize::from(channel)]) * alpha + 127) / 255)
    }

    /// Source over destination, in linear light.
    #[inline]
    pub(crate) fn over(&self, pixel: &mut [u8], source: [u32; 3], alpha: u32) {
        let keep = 255 - alpha;
        for (channel, light) in source.iter().enumerate() {
            let under = u32::from(self.linear[usize::from(pixel[channel])]);
            let mixed = light + (under * keep + 127) / 255;
            pixel[channel] = self.back[mixed.min(4095) as usize];
        }
        pixel[3] = (alpha + (u32::from(pixel[3]) * keep + 127) / 255).min(255) as u8;
    }
}

/// Interleaved gradient noise, 0 to 1, as the GPU's dither.wgsl has it.
fn noise(x: u32, y: u32) -> f32 {
    let at = (x as f32 + 0.5) * 0.067_110_56 + (y as f32 + 0.5) * 0.005_837_15;
    (52.982_918 * at.fract()).fract()
}

impl Gamma {
    /// `over` for the pixel at `at` of a slow fade: noise decides which of the two
    /// nearest levels shows, so that the fade has no bands. What a level shows
    /// exactly stays as it is.
    #[inline]
    pub(crate) fn over_dithered(
        &self,
        pixel: &mut [u8],
        source: [u32; 3],
        alpha: u32,
        at: [u32; 2],
    ) {
        let noise = noise(at[0], at[1]);
        let keep = 255 - alpha;
        for (channel, own) in source.iter().enumerate() {
            let under = u32::from(self.linear[usize::from(pixel[channel])]);
            let mixed = *own as f32 + (under * keep) as f32 / 255.0;
            let near = self.back[(mixed.round() as usize).min(4095)];
            let light = |level: u8| f32::from(self.linear[usize::from(level)]);
            let (low, high) = if light(near) > mixed {
                (near.saturating_sub(1), near)
            } else {
                (near, near.saturating_add(1))
            };
            let between = (mixed - light(low)) / (light(high) - light(low)).max(1.0);
            pixel[channel] = if between > noise { high } else { low };
        }
        pixel[3] = (alpha + (u32::from(pixel[3]) * keep + 127) / 255).min(255) as u8;
    }
}

impl Srgb for Gamma {
    fn decode(&self) -> &[u16; 256] {
        &self.linear
    }

    fn encode(&self) -> &[u8; 4096] {
        &self.back
    }

    /// Through the 12-bit tables.
    fn premultiplied(&self, channel: u8, alpha: u8) -> u8 {
        let straight = (u32::from(channel) * 255 / u32::from(alpha)).min(255) as usize;
        let light = f32::from(self.linear[straight]) * f32::from(alpha) / 255.0;
        self.back[light.round().clamp(0.0, 4095.0) as usize]
    }
}
