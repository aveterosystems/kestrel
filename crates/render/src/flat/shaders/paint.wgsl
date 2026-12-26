// Painted results: squares with a value at each corner, seen through a mask of the copper.
struct Tile {
    @location(0) at: vec2i,
    @location(1) side: i32,
    @location(2) values: vec4f,
}

struct Painted {
    @builtin(position) pos: vec4f,
    @location(0) place: vec2f,
    @location(1) @interpolate(flat) values: vec4f,
    // Pixels along a side.
    @location(2) @interpolate(flat) side: f32,
}

@vertex
fn paint_vertex(@builtin(vertex_index) vertex: u32, tile: Tile) -> Painted {
    var out: Painted;
    let corner = vec2u(vertex & 1u, vertex >> 1u);
    out.pos = ndc(px(tile.at + vec2i(corner) * tile.side));
    out.place = vec2f(corner);
    out.values = tile.values;
    out.side = f32(tile.side) * g.scale;
    return out;
}

@fragment
fn paint_fragment(s: Painted) -> @location(0) vec4f {
    let at = vec2i(s.pos.xy);
    let place = u32(g.paint.x);
    var masks: vec4f;
    switch place / 4u {
        case 0u: { masks = textureLoad(mask_0, at, 0); }
        case 1u: { masks = textureLoad(mask_1, at, 0); }
        case 2u: { masks = textureLoad(mask_2, at, 0); }
        default: { masks = textureLoad(mask_3, at, 0); }
    }
    let alpha = masks[place % 4u] * g.paint.y;
    if alpha <= 0.0 {
        discard;
    }
    let v = s.values;
    let ends = mix(v.xz, v.yw, s.place.x);
    let value = mix(ends.x, ends.y, s.place.y);
    let step = clamp(value, 0.0, 1.0) * 4.0;
    let first = min(u32(step), 3u);
    let near = g.ramp[first];
    let next = g.ramp[first + 1u];
    let through = mix(near.a, next.a, step - f32(first));
    // One that fades away keeps its own hue to the end.
    var colour = mix(near.rgb * near.a, next.rgb * next.a, step - f32(first)) / max(through, 1e-4);
    if g.paint.z > 0.0 {
        // How much the value changes from one pixel to the next.
        let slope = length(vec2f(mix(v.y - v.x, v.w - v.z, s.place.y), ends.y - ends.x)) / s.side;
        let apart = g.paint.z / max(slope, 1e-9);
        let off = abs(fract(value / g.paint.z + 0.5) - 0.5) * apart;
        let line = clamp(0.55 * g.ratio + 0.5 - off, 0.0, 1.0) * smoothstep(3.0, 8.0, apart / g.ratio);
        colour = mix(colour, vec3f(1.0), line * 0.5);
    }
    return finish(colour, alpha * through);
}
