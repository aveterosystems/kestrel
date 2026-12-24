struct Face {
    @location(1) z: f32,
    @location(2) side: f32,
    // One when its copper is drawn at half the size.
    @location(3) coarse: f32,
    @location(4) layer: u32,
    // Copper, mask openings, printing, holes.
    @location(5) a: vec4u,
    // Copper at its foot, copper whose rounded edge shows, paste, covered holes.
    @location(6) b: vec4u,
    // Lit copper here, lit copper below, lit barrels.
    @location(7) c: vec4u,
    // Its picture of results, whether those cover all of it, how solid it is there, that copper.
    @location(8) d: vec4u,
}

struct Board {
    @builtin(position) pos: vec4f,
    @location(0) at: vec3f,
    @location(1) @interpolate(flat) look: vec4f,
    @location(2) @interpolate(flat) a: vec4u,
    @location(3) @interpolate(flat) b: vec4u,
    @location(4) @interpolate(flat) c: vec4u,
    @location(5) @interpolate(flat) d: vec4u,
}

fn spread(at: vec2f, f: Face) -> Board {
    var out: Board;
    out.at = vec3f(at - mm_centre(), f.z);
    out.pos = clip(out.at);
    // However many layers there are, all their glass together hides as much.
    out.look = vec4f(f.side, f.coarse, f32(f.layer), 1.0 - pow(0.55, 1.0 / max(g.counts.y, 1.0)));
    out.a = f.a;
    out.b = f.b;
    out.c = f.c;
    out.d = f.d;
    return out;
}

@vertex
fn face_vertex(@location(0) at: vec2f, f: Face) -> Board {
    return spread(at, f);
}

fn read(px: vec2i, id: u32) -> f32 {
    if id == 255u {
        return 0.0;
    }
    return textureLoad(slots, px, i32(id / 4u), 0)[id % 4u];
}

// The same from a channel drawn at half the size.
fn read_coarse(pos: vec2f, id: u32) -> f32 {
    if id == 255u {
        return 0.0;
    }
    return textureSampleLevel(slots, smooth_sampler, pos * 0.5 / vec2f(textureDimensions(slots)), i32(id / 4u), 0.0)[id % 4u];
}

// Which way copper falls off around a pixel, one long at a straight edge and nothing `r` pixels away from it.
fn slope(px: vec2i, id: u32, r: f32) -> vec2f {
    var sum = vec2f(0.0);
    for (var i = 0; i < 8; i++) {
        let a = f32(i) * PI / 4.0;
        let d = vec2f(cos(a), sin(a));
        sum += d * (read(px + vec2i(round(d * r)), id) + read(px + vec2i(round(d * r * 0.5)), id));
    }
    return sum / 4.83;
}

fn plain_copper(b: Board) -> f32 {
    if b.look.y > 0.0 {
        return read_coarse(b.pos.xy, b.a.x);
    }
    return read(vec2i(b.pos.xy), b.a.x);
}

// Pulled apart, what is not copper turns to glass and each layer takes the colour it has in 2D.
fn sheet(b: Board, copper: f32, silk: f32) -> vec4f {
    let under = select(1u, 0u, b.look.x > 0.0);
    // They get even light, or they would not match each other.
    let own = g.layers[u32(b.look.z)].rgb + 0.02;
    let glass = mix(g.paints[LAMINATE].rgb, g.paints[MASK_TOP + under].rgb, 0.6) * 0.5;
    let print = silk * 0.9;
    let seen = max(copper, print);
    return vec4f(mix(glass, mix(own, g.paints[SILK_TOP + under].rgb * 0.9, print), seen), max(seen, b.look.w));
}

// With a net lit the rest steps back, and its copper shines through.
fn gilded(b: Board, colour: vec3f, alpha: f32) -> vec4f {
    let deep = read_coarse(b.pos.xy, b.c.y) * 0.5;
    let barrel = read_coarse(b.pos.xy, b.c.z) * 0.75;
    let here = read(vec2i(b.pos.xy), b.c.x);
    let shine = max(max(deep, barrel), here) * g.paint.x;
    let back = mix(alpha, alpha * 0.55 + 0.02, g.more.w * g.counts.z);
    return vec4f(mix(veiled(colour), g.paints[LIT].rgb * mix(0.72, 1.0, here), shine), max(back, shine));
}

