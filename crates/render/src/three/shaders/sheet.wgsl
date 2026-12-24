// A layer pulled apart for good. There may be dozens over each other, so all that can be is worked out beforehand.
struct Sheet {
    @builtin(position) pos: vec4f,
    @location(0) at: vec3f,
    @location(1) @interpolate(flat) own: vec3f,
    @location(2) @interpolate(flat) glass: vec4f,
    @location(3) @interpolate(flat) print: vec3f,
    // Copper, mask openings, printing, lit copper.
    @location(4) @interpolate(flat) ids: vec4u,
    @location(5) @interpolate(flat) coarse: f32,
    @location(6) @interpolate(flat) d: vec4u,
}

@vertex
fn sheet_vertex(@location(0) at: vec2f, f: Face) -> Sheet {
    let b = spread(at, f);
    let glass = sheet(b, 0.0, 0.0);
    var out: Sheet;
    out.pos = b.pos;
    out.at = b.at;
    out.own = tone(veiled(sheet(b, 1.0, 0.0).rgb));
    out.glass = vec4f(tone(veiled(glass.rgb)), glass.a);
    out.print = tone(veiled(g.paints[SILK_TOP + select(1u, 0u, f.side > 0.0)].rgb * 0.9));
    out.ids = vec4u(f.a.xyz, f.c.x);
    out.coarse = f.coarse;
    out.d = f.d;
    return out;
}

@fragment
fn sheet_fragment(s: Sheet) -> @location(0) vec4f {
    if gone(s.at) {
        discard;
    }
    let px = vec2i(s.pos.xy);
    var copper = 0.0;
    if s.coarse > 0.0 {
        copper = read_coarse(s.pos.xy, s.ids.x);
    } else {
        copper = read(px, s.ids.x);
    }
    var print = 0.0;
    if s.ids.z != 255u {
        print = read(px, s.ids.z) * (1.0 - read(px, s.ids.y)) * 0.9;
    }
    let seen = max(copper, print);
    var colour = mix(s.glass.rgb, mix(s.own, s.print, print), seen);
    var alpha = max(seen, s.glass.a);
    if g.more.w > 0.0 {
        let here = read(px, s.ids.w);
        let shine = here * g.paint.x;
        colour = mix(colour, g.paints[LIT].rgb * mix(0.72, 1.0, here), shine);
        alpha = max(mix(alpha, alpha * 0.55 + 0.02, g.more.w), shine);
    }
    let c = painted(s.pos.xy, s.d, copper, vec4f(colour, alpha));
    return vec4f(c.rgb * c.a, c.a);
}

