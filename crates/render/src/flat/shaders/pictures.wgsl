// Pictures from files, straight onto a sheet.
struct Framed {
    @builtin(position) pos: vec4f,
    @location(0) at: vec2f,
}

@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var picture_sampler: sampler;

@vertex
fn picture_vertex(@builtin(vertex_index) vertex: u32, @location(0) low: vec2i, @location(1) high: vec2i) -> Framed {
    var out: Framed;
    let corner = vec2u(vertex & 1u, vertex >> 1u);
    out.pos = ndc(px(select(low, high, corner == vec2u(1u))));
    out.at = vec2f(corner);
    return out;
}

@fragment
fn picture_fragment(p: Framed) -> @location(0) vec4f {
    let ink = textureSample(picture, picture_sampler, p.at);
    return finish(ink.rgb / max(ink.a, 0.001), ink.a);
}
