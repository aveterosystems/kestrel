struct Corner {
    @location(0) at: vec2i,
    @location(1) pull: vec2f,
    @location(2) bits: u32,
}

struct Patch {
    @builtin(position) pos: vec4f,
    @location(0) @interpolate(flat) strength: f32,
    @location(1) @interpolate(flat) bits: u32,
}

@vertex
fn area_vertex(v: Corner) -> Patch {
    var out: Patch;
    let at = mm(v.at);
    out.strength = kind_strength(v.bits);
    out.bits = v.bits;
    out.pos = clip(vec3f(at + v.pull * 4.0 * inset(at) * (1.0 - slot.hard), slot.z));
    out.pos.z = 0.5 * out.pos.w;
    return out;
}

// Pulled in by more than its own width a sliver turns inside out. The soft edges cover those.
fn inside_out(front: bool) -> bool {
    // Positive when the board is seen from above.
    return front == ((g.x.x * g.y.y - g.x.y * g.y.x) < 0.0);
}

@fragment
fn area_fragment(v: Patch, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    return slot.paint * select(v.strength, 0.0, inside_out(front));
}

// The same for lit copper, which appears as the light gets there.
fn reached(far: f32) -> f32 {
    if slot.plane < 0.0 {
        return 1.0;
    }
    return clamp((g.more.z * 1.06 - far) / 0.06, 0.0, 1.0);
}

fn field_far(pos: vec4f) -> f32 {
    if g.more.z >= 1.0 || slot.plane < 0.0 {
        return 0.0;
    }
    let p = under(pos.xy).at;
    return textureSampleLevel(field, smooth_sampler, p * g.field.zw + g.field.xy, i32(slot.plane), 0.0).x;
}

@vertex
fn lit_vertex(@builtin(vertex_index) vertex: u32, prim: Prim) -> Shape {
    var out = cover(vertex, prim, 1.0);
    if ((prim.bits >> 2u) & 7u) != AREA {
        out.far = unpack2x16unorm(prim.mask);
    }
    return out;
}

@fragment
fn lit_fragment(s: Shape) -> @location(0) vec4f {
    let p = under(s.pos.xy);
    let m = gap(s, p.at);
    var far = mix(s.far.x, s.far.y, m.along);
    var strength = 1.0;
    if ((s.bits >> 2u) & 7u) == AREA {
        far = field_far(s.pos);
        strength = slot.kinds[0].w;
    }
    return slot.paint * (covered(s, m, p.shift) * strength * reached(far));
}

@fragment
fn lit_area_fragment(v: Patch, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    var far = f32(v.bits >> 16u) / 65535.0;
    var strength = 1.0;
    if ((v.bits >> 2u) & 7u) == AREA {
        far = field_far(v.pos);
        strength = slot.kinds[0].w;
    }
    return slot.paint * select(strength, 0.0, inside_out(front)) * reached(far);
}

// The board itself along the cut.
@vertex
fn face_cover_vertex(@location(0) at: vec2f) -> @builtin(position) vec4f {
    var pos = clip(vec3f(at - mm_centre(), slot.z));
    pos.z = 0.5 * pos.w;
    return pos;
}

@fragment
fn face_cover_fragment() -> @location(0) vec4f {
    return slot.paint;
}

fn mm_centre() -> vec2f {
    return (vec2f(g.centre) + g.part) * 1e-6;
}

