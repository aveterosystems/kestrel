// Squares of results, each drawn at the height of its layer into the picture of a face.
struct Tile {
    @location(0) at: vec2i,
    @location(1) side: i32,
    @location(2) values: vec4f,
}

struct Painted {
    @builtin(position) pos: vec4f,
    @location(0) place: vec2f,
    @location(1) @interpolate(flat) values: vec4f,
}

@vertex
fn tile_vertex(@builtin(vertex_index) vertex: u32, tile: Tile) -> Painted {
    var out: Painted;
    let corner = vec2f(f32(vertex & 1u), f32(vertex >> 1u));
    let side = f32(tile.side) * 1e-6;
    let at = mm(tile.at);
    // A little wider than it is, or cracks would show where small squares meet the side of a large one.
    let pixel = max(dot(g.w, vec4f(at, slot.z, 1.0)), 1e-4) / (length(g.x.xyz) * g.half.x);
    out.place = corner + (corner - 0.5) * 0.05 * pixel / side;
    out.pos = clip(vec3f(at + out.place * side, slot.z));
    out.pos.z = 0.5 * out.pos.w;
    out.values = tile.values;
    return out;
}

// The same colours, lines and mixing as in `paint_fragment` of the 2D canvas.
@fragment
fn tile_fragment(s: Painted) -> @location(0) vec4f {
    let v = s.values;
    let ends = mix(v.xz, v.yw, s.place.x);
    let value = mix(ends.x, ends.y, s.place.y);
    let slope = length(vec2f(dpdx(value), dpdy(value)));
    var cover = 1.0;
    if slot.kinds[0].z < 255.0 {
        let id = u32(slot.kinds[0].z);
        cover = textureSampleLevel(slots, smooth_sampler, s.pos.xy * (1.0 + slot.coarse) / (2.0 * g.half), i32(id / 4u), 0.0)[id % 4u];
        cover = min(cover * slot.kinds[0].w, 1.0);
    }
    let step = clamp(value, 0.0, 1.0) * 4.0;
    let first = min(u32(step), 3u);
    let near = g.ramp[first];
    let next = g.ramp[first + 1u];
    let through = mix(near.a, next.a, step - f32(first));
    // One that fades away keeps its own hue to the end.
    var colour = mix(near.rgb * near.a, next.rgb * next.a, step - f32(first)) / max(through, 1e-4);
    if g.paint.z > 0.0 {
        let ratio = g.ratio / (1.0 + slot.coarse);
        let apart = g.paint.z / max(slope, 1e-9);
        let off = abs(fract(value / g.paint.z + 0.5) - 0.5) * apart;
        let line = clamp(0.55 * ratio + 0.5 - off, 0.0, 1.0) * smoothstep(3.0, 8.0, apart / ratio);
        colour = mix(colour, vec3f(1.0), line * 0.5);
    }
    // One that lets the board through lies over all that is there.
    let outer = min(min(g.ramp[0].a, g.ramp[1].a), min(g.ramp[3].a, g.ramp[4].a));
    if slot.kinds[0].y > 0.0 && min(outer, g.ramp[2].a) == 1.0 {
        return vec4f(mix(g.board.rgb, colour, slot.kinds[0].x), 1.0);
    }
    let a = cover * slot.kinds[0].x * through;
    return vec4f(colour * a, a);
}

