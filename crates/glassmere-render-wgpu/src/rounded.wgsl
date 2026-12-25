struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) local: vec2<f32>,
    @location(2) size: vec2<f32>,
    @location(3) color: vec4<f32>,
    // Top left, top right, bottom right and bottom left, limited to the box.
    @location(4) radii: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) radii: vec4<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.position = vec4<f32>(input.position, 0.0, 1.0);
    output.local = input.local;
    output.size = input.size;
    output.color = input.color;
    output.radii = input.radii;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let half = input.size * 0.5;
    let right = input.local.x >= half.x;
    let below = input.local.y >= half.y;
    let radii = input.radii;
    // The radius of the corner this pixel is nearest, as `quad.wgsl` has it.
    let radius = select(select(radii.x, radii.w, below), select(radii.y, radii.z, below), right);
    let q = abs(input.local - half) - half + vec2<f32>(radius);
    // Square quads tile, as `quad.wgsl` says: an edge with a square corner at
    // both ends tiles and takes no part in the distance, and an edge with a
    // round one at either end is softened along its whole length.
    let square = radii <= vec4<f32>(0.0);
    let tile_x = radius <= 0.0 && select(square.x && square.w, square.y && square.z, right);
    let tile_y = radius <= 0.0 && select(square.x && square.y, square.w && square.z, below);
    let edge = vec2<f32>(select(q.x, -1.0e9, tile_x), select(q.y, -1.0e9, tile_y));
    let outside = max(edge, vec2<f32>(0.0));
    let distance = length(outside) + min(max(edge.x, edge.y), 0.0) - radius;
    // How far the distance goes in a pixel, from the way it grows: out of a
    // round corner, or else across the nearer side. `fwidth(distance)` asks the
    // pixels beside this one, which may be nearest to another corner or side.
    // It says far more in the middle of the quad, which leaves a seam there,
    // and nothing at a square corner between two softened sides.
    let side = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), edge.x > edge.y);
    let grows = select(side, normalize(outside), max(edge.x, edge.y) > 0.0);
    let soft = dot(grows, fwidth(input.local));
    let rounded = 1.0 - smoothstep(-soft, soft, distance);
    let coverage = select(rounded, 1.0, tile_x && tile_y);
    return vec4<f32>(input.color.rgb, input.color.a * coverage);
}
