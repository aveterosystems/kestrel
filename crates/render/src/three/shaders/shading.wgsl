@group(1) @binding(1) var slots: texture_2d_array<f32>;
@group(1) @binding(2) var heights: texture_2d_array<f32>;
@group(1) @binding(3) var rows: texture_2d<f32>;

const KEY = vec3f(-0.4082, -0.5307, 0.7428);
const FILL = vec3f(0.7687, 0.3416, 0.5407);

struct Stuff {
    colour: vec3f,
    metal: f32,
    rough: f32,
    normal: vec3f,
}

// What light comes from one way, as a surface this rough sees it. No picture, only a sky and two soft lamps.
fn sky(d: vec3f, rough: f32) -> vec3f {
    let up = smoothstep(-0.55 - rough * 0.4, 0.75 + rough * 0.4, d.z);
    let base = mix(vec3f(0.10, 0.10, 0.105), vec3f(0.66, 0.68, 0.71), up);
    // A wide window behind the board makes flat faces change a little from one end to the other.
    let window = smoothstep(-0.25, 0.95, dot(d, vec3f(-0.21, -0.72, 0.66))) * 0.16;
    let tight = mix(60.0, 2.5, sqrt(rough));
    let key = exp(tight * (dot(d, KEY) - 1.0)) * mix(2.6, 0.75, sqrt(rough));
    let fill = exp(tight * 0.6 * (dot(d, FILL) - 1.0)) * mix(0.9, 0.3, sqrt(rough));
    return base + window + vec3f(1.0, 0.975, 0.93) * key + vec3f(0.90, 0.95, 1.0) * fill;
}

fn glow(n: vec3f, shade: vec2f) -> vec3f {
    let open = mix(vec3f(0.24, 0.24, 0.25), vec3f(0.46, 0.475, 0.50), n.z * 0.5 + 0.5) * shade.x;
    let key = vec3f(0.56, 0.545, 0.52) * max(dot(n, KEY), 0.0) * shade.y;
    let fill = vec3f(0.10, 0.105, 0.11) * max(dot(n, FILL), 0.0) * shade.x;
    return open + key + fill;
}

// How open the sky is above a place, and how much of the main lamp reaches it, from the map of heights.
fn shade(p: vec3f, n: vec3f, side: f32) -> vec2f {
    if g.more.y == 0.0 {
        return vec2f(1.0);
    }
    let layer = select(1, 0, side > 0.0);
    // Above the face of the board that this stands on.
    let h = select(g.faces.y - g.height - p.z, p.z + g.height - g.faces.x, side > 0.0);
    let uv = (p.xy + mm_centre() - g.map.xy) * g.map.zw;
    var open = 1.0;
    var r = 0.22;
    for (var i = 0; i < 6; i++) {
        let there = textureSampleLevel(heights, smooth_sampler, uv + n.xy * r * g.map.zw, layer, log2(max(r / g.more.x, 1.0))).x;
        let rise = max(there - h - 0.02 - r * 0.08, 0.0);
        open *= 1.0 - 0.34 * rise / (rise + r * 1.1);
        r *= 2.1;
    }
    var lamp = 1.0;
    var t = 0.12;
    for (var i = 0; i < 7; i++) {
        let there = textureSampleLevel(heights, smooth_sampler, uv + (KEY.xy * t + n.xy * 0.1) * g.map.zw, layer, log2(max(t * 0.30 / g.more.x, 1.0))).x;
        lamp = min(lamp, 1.0 - smoothstep(-0.12, 0.30, (there - h - KEY.z * t) / (t * 0.8 + 0.1)));
        t *= 1.75;
    }
    let edge = clamp(min(min(uv.x, uv.y), min(1.0 - uv.x, 1.0 - uv.y)) * 50.0, 0.0, 1.0);
    return mix(vec2f(1.0), vec2f(open, mix(0.32, 1.0, lamp)), g.more.y * edge);
}

fn towards_eye(p: vec3f) -> vec3f {
    return normalize(select(g.eye.xyz, g.eye.xyz - p, g.eye.w > 0.0));
}

// Below the board the light is the same as above it, as if it were always turned to the lamps.
fn lit(s: Stuff, p: vec3f, side: f32, shadow: vec2f) -> vec3f {
    let up = vec3f(1.0, 1.0, side);
    let v = towards_eye(p) * up;
    let n = s.normal * up;
    let nv = clamp(dot(n, v), 0.0, 1.0);
    let base = mix(vec3f(0.04), s.colour, s.metal);
    let edge = pow(1.0 - nv, 5.0) * (1.0 - s.rough) * 0.6;
    let mirror = sky(reflect(-v, n), s.rough) * (base + (1.0 - base) * edge);
    let deep = mix(1.0, shadow.x * mix(1.0, shadow.y, 0.5), 0.9);
    return s.colour * (1.0 - s.metal) * glow(n, shadow) + mirror * deep;
}

// Bright spots roll off instead of clipping.
fn tone(c: vec3f) -> vec3f {
    let x = max(c, vec3f(0.0));
    return select(x, 0.75 + 0.25 * (1.0 - exp(-(x - 0.75) / 0.25)), x > vec3f(0.75));
}

const MASK_TOP = 0u;
const SILK_TOP = 2u;
const FINISH = 4u;
const COPPER = 5u;
const LAMINATE = 6u;
const LIT = 7u;
const SELECTED = 8u;
const HOVERED = 9u;

fn veiled(c: vec3f) -> vec3f {
    // With a net lit the rest steps back towards the ground.
    return mix(c, g.ground.rgb * 0.6 + dot(c, vec3f(0.25, 0.6, 0.15)) * 0.16, 0.78 * g.more.w);
}

