// The fragment shader of the `shader` example: a domain-warped plasma that
// fills a rectangle of the window.
//
// The vertex stage draws one triangle that covers all of clip space, and the
// application sets the viewport to the rectangle it is given, so the part of
// the triangle that shows is exactly that rectangle and `uv` runs from -1 to 1
// across it.

struct Params {
    // Seconds, the rectangle's width over its height, the zoom, the warp.
    a: vec4<f32>,
    // The hue in radians; the rest is padding the uniform's alignment asks for.
    b: vec4<f32>,
}

@group(0) @binding(0) var<uniform> params: Params;

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> Varying {
    let x = f32(i32(index) / 2) * 4.0 - 1.0;
    let y = f32(i32(index) % 2) * 4.0 - 1.0;
    var out: Varying;
    out.position = vec4<f32>(x, y, 0.0, 1.0);
    // Clip space points up and a picture's rows run down.
    out.uv = vec2<f32>(x, -y);
    return out;
}

const TAU: f32 = 6.2831855;

// Three cosines a third of a turn apart, shifted by the hue.
fn palette(t: f32, hue: f32) -> vec3<f32> {
    let phase = vec3<f32>(0.0, 2.0943952, 4.1887903) + hue;
    return 0.5 + 0.5 * cos(TAU * t + phase);
}

@fragment
fn fs_main(in: Varying) -> @location(0) vec4<f32> {
    let time = params.a.x;
    let aspect = params.a.y;
    let zoom = params.a.z;
    let warp = params.a.w;
    let hue = params.b.x;

    var p = in.uv * vec2<f32>(aspect, 1.0) * zoom;
    // Each pass bends the plane by a smaller, faster sine of where it is.
    for (var i = 1; i < 5; i = i + 1) {
        let k = f32(i);
        p = p + warp * 0.6 / k * vec2<f32>(
            sin(k * p.y + time * 0.7 + k),
            cos(k * p.x - time * 0.5 + 1.3 * k),
        );
    }
    let field = 0.5 + 0.5 * sin(p.x * 1.7 + p.y * 1.3 + time * 0.4);
    let rings = 0.5 + 0.5 * sin(length(p) * 3.0 - time);
    let value = mix(field, rings, 0.35);

    var colour = palette(value + 0.15 * time * 0.1, hue);
    // Darken toward the corners so the picture sits in its frame.
    colour = colour * (1.0 - 0.28 * dot(in.uv, in.uv) * 0.5);
    // The palette is written as the colours on screen, and the target
    // converts what a shader writes from linear light to sRGB.
    return vec4<f32>(pow(colour, vec3<f32>(2.2)), 1.0);
}
