// One layer's copper, as strength without colour. Overlaps keep the strongest, so they never darken.
@vertex
fn mask_vertex(@builtin(vertex_index) vertex: u32, prim: Prim) -> Shape {
    var out = cover(vertex, prim, 0.0, strength(prim.bits, prim.mask), max(0.5, g.layers[(prim.bits >> 8u) & 255u].w));
    // How much stronger the edge of an opening is than its inside.
    let edge = select(1.0, 1.0 / g.classes[1].z, ((prim.bits >> 2u) & 7u) == OPENING);
    out.paint = vec4f(g.layers[(prim.bits >> 8u) & 255u].x, edge, 0.0, 0.0);
    return out;
}

@fragment
fn mask_fragment(s: Shape) -> @location(0) vec4f {
    let d = measure(s).x;
    let edge = mix(1.0, s.paint.y, clamp(d + RIM * g.ratio + 0.5, 0.0, 1.0));
    return channel(s.paint.x) * clamp(0.5 - d, 0.0, 1.0) * s.more.w * edge;
}

struct Corner {
    @location(0) at: vec2i,
    @location(1) pull: vec2f,
    @location(2) bits: u32,
}

struct Area {
    @builtin(position) pos: vec4f,
    @location(0) @interpolate(flat) paint: vec4f,
    @location(1) @interpolate(flat) bits: u32,
}

// The copper layers that `span` in prims.rs stands for.
fn span_mask(span: u32) -> u32 {
    let count = span >> 5u;
    if count == 0u {
        return 0xffffffffu;
    }
    return (0xffffffffu >> (32u - count)) << (span & 31u);
}

@vertex
fn area_vertex(v: Corner) -> Area {
    return area_of(v, span_mask(v.bits >> 16u));
}

@vertex
fn lit_area_vertex(v: Corner) -> Area {
    return area_of(v, 0xffffffffu);
}

fn area_of(v: Corner, mask: u32) -> Area {
    var out: Area;
    let layer = g.layers[(v.bits >> 8u) & 255u];
    // The last is only for lit copper, which has how far the light travels where the rest has its layers.
    out.paint = vec4f(layer.x, strength(v.bits, mask), layer.w, f32(v.bits >> 16u) / 65535.0);
    out.bits = v.bits;
    out.pos = ndc(px(v.at) + v.pull * 4.0 * g.inset);
    return out;
}

// Pulled in by more than its own width a sliver turns inside out. The soft edges cover those.
fn inside_out(front: bool) -> bool {
    return front == (g.flip > 0.0);
}

@fragment
fn area_fragment(v: Area, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    return channel(v.paint.x) * select(v.paint.y, 0.0, inside_out(front));
}

// The same for lit copper, which appears as the light gets there.
@group(0) @binding(1) var field: texture_2d_array<f32>;
@group(0) @binding(2) var smooth_sampler: sampler;

fn reached(far: f32) -> f32 {
    return clamp((g.front * 1.06 - far) / 0.06, 0.0, 1.0);
}

fn field_far(pos: vec2f, layer: f32) -> f32 {
    let p = (pos - g.half) / vec2f(g.flip, 1.0);
    let size = vec2f(textureDimensions(field));
    return textureSampleLevel(field, smooth_sampler, (p * g.field_scale + g.field_from) / size, i32(layer), 0.0).x;
}

@vertex
fn lit_vertex(@builtin(vertex_index) vertex: u32, prim: Prim) -> Shape {
    var out = cover(vertex, prim, 0.0, strength(prim.bits, 0xffffffffu), 0.5);
    let layer = g.layers[(prim.bits >> 8u) & 255u];
    if ((prim.bits >> 2u) & 7u) != AREA {
        let ends = unpack2x16unorm(prim.mask);
        out.far = vec2f(mix(ends.x, ends.y, out.far.x), mix(ends.x, ends.y, out.far.y));
    }
    out.paint = vec4f(layer.x, layer.w, 0.0, 0.0);
    return out;
}

@vertex
fn glow_vertex(@builtin(vertex_index) vertex: u32, prim: Prim) -> Shape {
    var out = cover(vertex, prim, g.halo, 1.0, 0.5);
    let layer = g.layers[(prim.bits >> 8u) & 255u];
    let ends = unpack2x16unorm(prim.mask);
    out.far = vec2f(mix(ends.x, ends.y, out.far.x), mix(ends.x, ends.y, out.far.y));
    // Every layer's glow shares the first channel, under all the lit copper.
    out.paint = vec4f(0.0, layer.w, 0.0, 0.0);
    return out;
}

@fragment
fn lit_fragment(s: Shape) -> @location(0) vec4f {
    let m = measure(s);
    var far = mix(s.far.x, s.far.y, m.y);
    if ((s.bits >> 2u) & 7u) == AREA {
        far = field_far(s.pos.xy, s.paint.y);
    }
    return channel(s.paint.x) * clamp(0.5 + s.more.z - m.x, 0.0, 1.0) * s.more.w * reached(far);
}

@fragment
fn lit_area_fragment(v: Area, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    var far = v.paint.w;
    if ((v.bits >> 2u) & 7u) == AREA {
        far = field_far(v.pos.xy, v.paint.z);
    }
    return channel(v.paint.x) * select(v.paint.y, 0.0, inside_out(front)) * reached(far);
}
