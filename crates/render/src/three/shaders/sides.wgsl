struct Side {
    @builtin(position) pos: vec4f,
    @location(0) at: vec3f,
    @location(1) normal: vec3f,
    @location(2) plated: f32,
}

@vertex
fn wall_vertex(@location(0) at: vec2f, @location(1) normal: vec2f, @location(2) more: vec2f) -> Side {
    var out: Side;
    out.at = vec3f(at - mm_centre(), mix(g.faces.y, g.faces.x, more.x) - g.height);
    out.pos = clip(out.at);
    out.normal = vec3f(normal, 0.0);
    out.plated = more.y;
    return out;
}

@fragment
fn wall_fragment(s: Side) -> @location(0) vec4f {
    if gone(s.at) {
        discard;
    }
    let z = s.at.z + g.height;
    let tall = max(fwidth(s.at.z), 1e-6);
    let deep = clamp((g.faces.x - z) / 0.9, 0.0, 1.0);
    // Milled laminate is matt, with the faintest trace of its layers of glass where they are large enough to see.
    let weave = 1.0 + 0.05 * sin(z * 55.0) * clamp(0.055 / tall - 0.4, 0.0, 1.0);
    let laminate = g.paints[LAMINATE].rgb * weave * mix(1.0, 0.86, deep);
    // The rim of the mask may be thinner than a pixel.
    let up = z > 0.0;
    let past = select(g.faces.w - z, z - g.faces.z, up);
    let rim = clamp(past / tall + 0.5, 0.0, 1.0);
    var stuff = Stuff(mix(laminate, g.paints[select(1u, 0u, up)].rgb, rim), 0.0, mix(0.85, 0.4, rim), normalize(s.normal));
    if s.plated > 0.5 {
        let finish = g.paints[FINISH];
        stuff = Stuff(finish.rgb, 1.0, finish.a, normalize(s.normal));
    }
    return vec4f(tone(veiled(lit(stuff, s.at, 1.0, vec2f(0.95, 0.9)))), 1.0);
}

struct Tube {
    @builtin(position) pos: vec4f,
    @location(0) at: vec3f,
    @location(1) normal: vec3f,
    // Plated, lit, and how deep below the nearer face.
    @location(2) more: vec3f,
}

const SIDES = 20u;

fn tube(vertex: u32, h: Drill, grow: f32, lit: f32) -> Tube {
    var out: Tube;
    out.pos = NEVER;
    let a = mm(h.a);
    let b = mm(h.b);
    let r = h.r * 1e-6 + select(0.0, h.plating * 1e-6, slot.grow > 0.0) + grow;
    // Small ones get fewer sides, and the rest of their corners all fall on the first.
    let wide = r * length(g.x.xyz) * g.half.x / max(dot(g.w, vec4f(a, -g.height, 1.0)), 1e-4);
    let sides = select(select(SIDES, 10u, wide < 20.0), 6u, wide < 5.0);
    let i = min(vertex / 2u, sides) % sides;
    let line = b - a;
    let long = length(line);
    let u = select(vec2f(1.0, 0.0), line / max(long, 1e-9), long > 1e-7);
    let angle = (f32(i) + 0.5) / f32(sides) * 2.0 * PI;
    let way = u * cos(angle) + vec2f(-u.y, u.x) * sin(angle);
    let first = g.levels[min(countTrailingZeros(h.span), 31u)];
    let last = g.levels[31u - min(countLeadingZeros(h.span), 31u)];
    var top = first.x;
    var bottom = last.y;
    if (h.net >> 31u) == 0u || g.counts.z == 0.0 {
        // Holes of parts go right through the mask too.
        top = select(top, g.faces.x, (h.span & 1u) != 0u);
        bottom = select(bottom, g.faces.y, (h.span >> u32(g.counts.y - 1.0)) == 1u);
    }
    let z = select(top, bottom, vertex % 2u == 1u);
    out.at = vec3f(select(a, b, dot(way, u) > 0.0) + way * r, z - g.height);
    out.pos = clip(out.at);
    out.normal = vec3f(way, 0.0);
    out.more = vec3f(select(0.0, 1.0, h.plating > 0.0), lit, z);
    return out;
}

@vertex
fn tube_vertex(@builtin(vertex_index) vertex: u32, h: Drill) -> Tube {
    return tube(vertex, h, 0.0, 0.0);
}

@vertex
fn lit_tube_vertex(@builtin(vertex_index) vertex: u32, h: Drill) -> Tube {
    return tube(vertex, h, 0.004, 1.0);
}

@fragment
fn tube_fragment(t: Tube) -> @location(0) vec4f {
    if gone(t.at) {
        discard;
    }
    let v = towards_eye(t.at);
    var n = normalize(t.normal);
    let inside = dot(n, v) < 0.0;
    n = select(n, -n, inside);
    let finish = g.paints[FINISH];
    var stuff = Stuff(finish.rgb, 1.0, max(finish.a, 0.4), n);
    if t.more.x < 0.5 {
        stuff = Stuff(g.paints[LAMINATE].rgb, 0.0, 0.85, n);
    }
    // Little light gets down a hole.
    let deep = min(g.faces.x - t.more.z, t.more.z - g.faces.y);
    let dark = select(1.0, mix(1.0, 0.45, smoothstep(0.0, 0.8, deep)), inside);
    var colour = veiled(lit(stuff, t.at, select(-1.0, 1.0, v.z > 0.0), vec2f(dark)) * dark);
    if t.more.y > 0.5 {
        colour = mix(colour, g.paints[LIT].rgb * (0.75 + 0.25 * abs(dot(n, v))), g.paint.x * g.more.z);
    }
    return vec4f(tone(colour), 1.0);
}

