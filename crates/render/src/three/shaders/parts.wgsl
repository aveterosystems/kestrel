struct Instance {
    @location(3) x: vec4f,
    @location(4) y: vec4f,
    @location(5) z: vec4f,
    // The same for normals, and how solid it is, whether it is selected, and which side it is on.
    @location(6) nx: vec4f,
    @location(7) ny: vec4f,
    @location(8) nz: vec4f,
}

struct Part {
    @invariant @builtin(position) pos: vec4f,
    @location(0) at: vec3f,
    @location(1) normal: vec3f,
    @location(2) @interpolate(flat) colour: vec4f,
    @location(3) @interpolate(flat) more: vec4f,
}

fn stand(at: vec4f, i: Instance) -> vec3f {
    let q = vec4f(at.xyz, 1.0);
    let up = select(g.lift.y, g.lift.x, i.nz.w > 0.0);
    return vec3f(dot(i.x, q), dot(i.y, q), dot(i.z, q) + up) - vec3f(mm_centre(), g.height);
}

@vertex
fn part_vertex(@location(0) at: vec4f, @location(1) normal: vec4f, @location(2) colour: vec4f, i: Instance) -> Part {
    var out: Part;
    out.at = stand(at, i);
    out.pos = clip(out.at);
    out.normal = vec3f(dot(i.nx.xyz, normal.xyz), dot(i.ny.xyz, normal.xyz), dot(i.nz.xyz, normal.xyz));
    out.colour = vec4f(pow(colour.rgb, vec3f(2.2)), colour.a);
    out.more = vec4f(round(at.w * 65535.0), i.nx.w, i.ny.w, i.nz.w);
    return out;
}

// What is cut is polished and seen in even light.
fn bright(p: vec3f) -> f32 {
    return 0.72 + 0.28 * abs(dot(towards_eye(p), g.cut.xyz));
}

fn part_colour(p: Part) -> vec4f {
    let v = towards_eye(p.at);
    var n = normalize(p.normal);
    let back = dot(n, v) < 0.0;
    n = select(n, -n, back);
    let side = p.more.w;
    if CUT && back && p.colour.a > 0.99 {
        // The inside of something cut open is filled: its back is drawn as if it were the face of the cut.
        return vec4f(tone(veiled((p.colour.rgb * 0.85 + 0.02) * bright(p.at))), 1.0);
    }
    var stuff = Stuff(p.colour.rgb, 0.0, 0.42, n);
    if p.more.x == 1.0 {
        // Tin is bright but far from a mirror.
        stuff = Stuff(p.colour.rgb * 0.98, 1.0, 0.32, n);
    } else if p.more.x == 2.0 {
        stuff.rough = 0.72;
    }
    let shadow = shade(p.at + n * 0.02, n, side);
    let c = lit(stuff, p.at, side, shadow);
    return vec4f(tone(veiled(c)), p.colour.a);
}

@fragment
fn part_fragment(p: Part) -> @location(0) vec4f {
    if gone(p.at) {
        discard;
    }
    return vec4f(part_colour(p).rgb, 1.0);
}

// Parts that let light through: glass, and all of them when the view asks to see past them.
@fragment
fn clear_fragment(p: Part) -> @location(0) vec4f {
    if gone(p.at) {
        discard;
    }
    let c = part_colour(p);
    let rim = pow(1.0 - abs(dot(normalize(p.normal), towards_eye(p.at))), 3.0);
    let a = clamp(c.a * p.more.y * mix(0.85, 1.6, rim), 0.0, 1.0);
    return vec4f(c.rgb * a, a);
}

@fragment
fn hidden_fragment(p: Part) {
    if gone(p.at) {
        discard;
    }
}

