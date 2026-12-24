// How high things stand above the board, straight up.
struct Tall {
    @builtin(position) pos: vec4f,
    @location(0) up: f32,
}

@vertex
fn tall_vertex(@location(0) at: vec4f, i: Instance) -> Tall {
    var out: Tall;
    let p = stand(at, i);
    out.up = select(g.faces.y - p.z - g.height, p.z + g.height - g.faces.x, slot.z > 0.0);
    let uv = (p.xy + mm_centre() - g.map.xy) * g.map.zw;
    out.pos = vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.5, 1.0);
    return out;
}

@fragment
fn tall_fragment(t: Tall) -> @location(0) vec4f {
    return vec4f(max(t.up, 0.0), 0.0, 0.0, 1.0);
}

// Half as large, each pixel the middle of the sixteen around it.
@group(1) @binding(4) var finer: texture_2d<f32>;

@vertex
fn whole_vertex(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    return vec4f(f32(vertex & 1u) * 4.0 - 1.0, f32(vertex >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

@fragment
fn half_fragment(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let one = 1.0 / vec2f(textureDimensions(finer));
    let at = pos.xy * 2.0 * one;
    var sum = 0.0;
    for (var i = 0; i < 4; i++) {
        let off = vec2f(f32(i & 1) * 2.0 - 1.0, f32(i >> 1) * 2.0 - 1.0);
        sum += textureSampleLevel(finer, smooth_sampler, at + off * one, 0.0).x;
    }
    return vec4f(sum * 0.25, 0.0, 0.0, 1.0);
}

