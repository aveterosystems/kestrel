// The room that things ask a track to leave: a light fill with a line at its limit, on the board only.

// The place of the ink in the palette.
const INK = 134u;
// Pixels across the line at the limit.
const LIMIT = 1.4;
// How much stronger the line is than the fill.
const LIMIT_OVER_FILL = 2.4;
// The part of its reach where it has its full strength.
const FULL = 0.3;

@vertex
fn shade_vertex(@builtin(vertex_index) vertex: u32, prim: Prim) -> Shape {
    return cover(vertex, prim, 0.0, 1.0, 0.5);
}

@fragment
fn shade_fragment(s: Shape) -> @location(0) vec4f {
    let d = measure(s).x;
    return vec4f(0.0, clamp(0.5 - d, 0.0, 1.0), clamp(0.5 - d - LIMIT * g.ratio, 0.0, 1.0), 0.0);
}

@vertex
fn shade_area_vertex(v: Corner) -> Area {
    return area_of(v, 0xffffffffu);
}

@fragment
fn shade_area_fragment(v: Area, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    return select(vec4f(0.0, 1.0, 1.0, 0.0), vec4f(0.0), inside_out(front));
}

@fragment
fn shading_fragment(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let mask = textureLoad(mask_0, vec2i(pos.xy), 0);
    var strength = g.shade.w;
    if g.shade.z > 0.0 {
        let p = (pos.xy - g.half) / vec2f(g.flip, 1.0);
        strength *= 1.0 - smoothstep(FULL, 1.0, length(p - g.shade.xy) / g.shade.z);
    }
    let line = min(strength * LIMIT_OVER_FILL, 1.0);
    let ink = g.palette[INK];
    return finish(ink.rgb, mix(line * mask.y, strength, mask.z) * mask.x * ink.a);
}
