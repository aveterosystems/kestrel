// Letters.
struct Letter {
    @location(0) at: vec2f,
    @location(1) along: vec2f,
    @location(2) cell: vec4u,
    @location(3) colour: u32,
    @location(4) halo: f32,
}

struct Glyph {
    @builtin(position) pos: vec4f,
    @location(0) at: vec2f,
    @location(1) @interpolate(flat) colour: u32,
    @location(2) @interpolate(flat) size: vec2f,
}

@group(1) @binding(0) var letters: texture_2d<f32>;
@group(1) @binding(1) var letter_sampler: sampler;

const EM = 40.0;
const SPREAD = 0.35;

@vertex
fn letter_vertex(@builtin(vertex_index) vertex: u32, l: Letter) -> Glyph {
    var out: Glyph;
    let corner = vec2f(f32(vertex & 1u), f32(vertex >> 1u));
    let cell = vec4f(l.cell);
    let em = corner * cell.zw / EM - vec2f(0.35, 1.4);
    let p = l.at + l.along * em.x + vec2f(-l.along.y, l.along.x) * em.y;
    out.pos = vec4f(p.x * abs(g.flip) / g.half.x, -p.y / g.half.y, 0.0, 1.0);
    out.at = (cell.xy + corner * cell.zw) / vec2f(textureDimensions(letters));
    out.colour = l.colour;
    out.size = vec2f(length(l.along), l.halo);
    return out;
}

@fragment
fn letter_fragment(l: Glyph) -> @location(0) vec4f {
    let far = (1.0 - textureSampleLevel(letters, letter_sampler, l.at, 0.0).x) * SPREAD * l.size.x;
    let pen = max(l.size.x * 0.072, 0.55);
    let ink = clamp(pen + 0.5 - far, 0.0, 1.0);
    let colour = g.palette[l.colour];
    if l.size.y == 0.0 {
        return finish(colour.rgb, ink * colour.a);
    }
    let reach = min(l.size.y, SPREAD * l.size.x - pen - 1.0);
    let halo = clamp(pen + reach + 0.5 - far, 0.0, 1.0) * 0.8;
    let ground = g.palette[142u];
    let under = finish(ground.rgb, halo);
    return (finish(colour.rgb, ink) + under * (1.0 - ink)) * colour.a;
}
