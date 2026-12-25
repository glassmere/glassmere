// Noise that breaks up the bands of a slow fade, for the shaders that draw one.
// It goes before their source.
//
// A dark page has a dozen 8-bit levels for a shadow to fade through, each many
// pixels wide. The target rounds what is blended, and what is under the fade is
// not known here, so it is taken for a dark grey (27 of 255): bands show on a
// dark page, and a light one has levels many times larger, where the noise is
// lost in the rounding.

const PAGE: f32 = 0.011;
// The alpha that takes the page to its next level.
const FIRST: f32 = 0.0585;

// How far apart two neighbouring 8-bit sRGB levels are at this linear light.
fn level(light: vec3<f32>) -> vec3<f32> {
    return max(0.00892 * pow(max(light, vec3<f32>(0.0)), vec3<f32>(0.5833)), vec3<f32>(0.0003));
}

// Interleaved gradient noise, 0 to 1: as even as an ordered pattern, without
// its grid.
fn noise(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
}

// `color` with noise of one level in what blending it by `alpha` gives. It comes
// in with the first level, so that a fade begins without a rim.
fn dither(pixel: vec2<f32>, color: vec3<f32>, alpha: f32) -> vec3<f32> {
    let step = 0.95 * level(mix(vec3<f32>(PAGE), color, alpha));
    // A source below 0 or above 1 is cut there, so over black the noise only
    // lightens and over white it only darkens, by what shows of the page.
    let shows = PAGE * (1.0 - alpha);
    let up = clamp(0.5 * step - color * alpha, vec3<f32>(0.0), vec3<f32>(shows));
    let down = clamp(0.5 * step - (1.0 - color) * alpha, vec3<f32>(0.0), vec3<f32>(shows));
    // Blending multiplies by alpha, which the division undoes.
    return color + ((noise(pixel) - 0.5) * step + up - down) / max(alpha, FIRST);
}
