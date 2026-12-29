// The line round a whole net: all of it, grown by two widths, and what lies between them.

// Pixels from the copper to the line, and across the line.
const TRACE_OFF = 1.6;
const TRACE_WIDTH = 1.6;

@vertex
fn trace_vertex(@builtin(vertex_index) vertex: u32, prim: Prim) -> Shape {
    return cover(vertex, prim, (TRACE_OFF + TRACE_WIDTH) * g.ratio, 1.0, 0.5);
}

@fragment
fn trace_fragment(s: Shape) -> @location(0) vec4f {
    let d = measure(s).x - TRACE_OFF * g.ratio;
    return vec4f(clamp(0.5 - d + TRACE_WIDTH * g.ratio, 0.0, 1.0), clamp(0.5 - d, 0.0, 1.0), 0.0, 0.0);
}

@fragment
fn trace_area_fragment(v: Area, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    return select(vec4f(1.0, 1.0, 0.0, 0.0), vec4f(0.0), inside_out(front));
}

@fragment
fn tracing_fragment(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let mask = textureLoad(mask_0, vec2i(pos.xy), 0);
    let ink = g.palette[INK];
    return finish(ink.rgb, (mask.x - mask.y) * ink.a);
}
