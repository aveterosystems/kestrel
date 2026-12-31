// Everything is worked out in pixels from the middle of the picture, with x still as on the board:
// a flipped view only mirrors the last step. Board places are whole nanometres and the camera's is
// taken away before anything becomes a float, so nothing shakes far from the origin.

struct Globals {
    half: vec2f,
    // Below zero from the other side, and between -1 and 1 while the board turns over.
    flip: f32,
    // Pixels for each nanometre.
    scale: f32,
    centre: vec2i,
    part: vec2f,
    // How far triangles stop short of an edge, in pixels. The edge itself is drawn softly on top.
    inset: f32,
    ratio: f32,
    // Copper layers that show, and the active one.
    shown: u32,
    active_mask: u32,
    // How strongly rings show when they are not on the active layer.
    others: f32,
    // How far the light has come, from 0 to 1.
    front: f32,
    // From pixels to places on the grid of distances.
    field_scale: f32,
    halo: f32,
    field_from: vec2f,
    linear: f32,
    // How strongly the light on a sheet shows.
    fade: f32,
    classes: array<vec4f, 2>,
    // For each layer: channel, strength of items, strength of areas, and half its thinnest line in pixels. Below zero
    // that is how much of their width its lines keep from afar.
    // For lit copper the last is its place in the grid of distances.
    layers: array<vec4f, 132>,
    palette: array<vec4f, 159>,
    // For painted results: their place among the masks, how strongly they show, and the step between contour lines.
    paint: vec4f,
    // For the room that things ask of a track: where it is strongest, how far from there it is gone, or 0 for never,
    // and how strong it is.
    shade: vec4f,
    // Whether pads with rounded corners have square ones. The rest is unused.
    look: vec4f,
    // How copper in the colours of its nets is drawn: which style, the pixels until it repeats, and where the board's
    // origin lies in that.
    pattern: vec4f,
    ramp: array<vec4f, 5>,
}

@group(0) @binding(0) var<uniform> g: Globals;

const LINE = 0u;
const ARC = 1u;
const BOX = 2u;
const EDGE = 3u;
const AREA = 3u;
const PAD = 1u;
// The class of openings in the mask.
const OPENING = 6u;
// Pixels across the edge of an opening.
const RIM = 1.4;
// The class of what belongs to a part that is not placed.
const UNPLACED = 7u;
const NEVER = vec4f(0.0, 0.0, 2.0, 1.0);

struct Prim {
    @location(0) a: vec2i,
    @location(1) b: vec2i,
    @location(2) r: f32,
    @location(3) e: f32,
    @location(4) bits: u32,
    @location(5) mask: u32,
}

struct Shape {
    @builtin(position) pos: vec4f,
    @location(0) @interpolate(flat) a: vec2f,
    @location(1) @interpolate(flat) b: vec2f,
    // Half width, half angle or turn, extra pixels, strength.
    @location(2) @interpolate(flat) more: vec4f,
    @location(3) @interpolate(flat) bits: u32,
    // Channel or colour, outline width, dash, unused.
    @location(4) @interpolate(flat) paint: vec4f,
    // How far the light travels to the start and to the end.
    @location(5) @interpolate(flat) far: vec2f,
}

fn px(p: vec2i) -> vec2f {
    return (vec2f(p - g.centre) - g.part) * g.scale;
}

fn ndc(p: vec2f) -> vec4f {
    return vec4f(p.x * g.flip / g.half.x, -p.y / g.half.y, 0.0, 1.0);
}

fn turn(p: vec2f, angle: f32) -> vec2f {
    let c = cos(angle);
    let s = sin(angle);
    return vec2f(p.x * c + p.y * s, p.y * c - p.x * s);
}

// d * m / 65536, exact to a nanometre.
fn portion(d: vec2i, m: i32) -> vec2i {
    let low = (vec2u(d) & vec2u(0xffffu)) * u32(m);
    return (d >> vec2u(16u)) * m + vec2i(low >> vec2u(16u));
}

fn class_strength(bits: u32) -> f32 {
    let c = (bits >> 2u) & 7u;
    return g.classes[c / 4u][c % 4u];
}

fn strength(bits: u32, mask: u32) -> f32 {
    let layer = g.layers[(bits >> 8u) & 255u];
    var s = select(layer.y, layer.z, ((bits >> 2u) & 7u) == AREA) * class_strength(bits);
    if mask != 0xffffffffu {
        if (mask & g.shown) == 0u {
            return 0.0;
        }
        if (mask & g.active_mask) == 0u {
            s *= g.others;
        }
    }
    return s;
}

// Thinner than a pixel a line stays a pixel wide and gets fainter, but never disappears.
// Lines that have a wider minimum, like the board's edge, keep their full strength.
fn faint(r: f32, least: f32) -> f32 {
    return select(1.0, clamp(2.0 * r, 0.45, 1.0), least <= 0.5);
}

// Pads are easier to tell apart and to read with square corners. Round ones and long ones stay as they are.
fn corner_radius(prim: Prim) -> f32 {
    let kind = (prim.bits >> 2u) & 7u;
    let is_round = prim.r > 0.999 * f32(min(prim.b.x, prim.b.y));
    return select(prim.r, 0.0, g.look.x > 0.0 && (kind == PAD || kind == OPENING) && !is_round);
}

// The four corners of a box around a solid. `grow` and `least`, half the thinnest line, are in pixels.
fn cover(vertex: u32, prim: Prim, grow: f32, s: f32, least: f32) -> Shape {
    var out: Shape;
    let kind = prim.bits & 3u;
    let corner = vec2f(f32(vertex & 1u), f32(vertex >> 1u)) * 2.0 - 1.0;
    let room = grow + 1.5;
    var alpha = s;
    var at: vec2f;
    out.bits = prim.bits;
    out.pos = NEVER;
    out.far = vec2f(0.0, 1.0);
    if kind == LINE || kind == EDGE {
        var a = prim.a;
        var b = prim.b;
        let d = b - a;
        let long = length(vec2f(d)) * g.scale;
        // Only the stretch near the picture, since a float cannot hold the ends of a very long line exactly.
        if long > 60000.0 {
            let back = vec2f(g.centre - a);
            let near = dot(back, vec2f(d)) / dot(vec2f(d), vec2f(d));
            let reach = 30000.0 / long;
            let lo = i32(clamp(floor((near - reach) * 65536.0), 0.0, 65536.0));
            let hi = i32(clamp(ceil((near + reach) * 65536.0), 0.0, 65536.0));
            b = a + portion(d, hi);
            a = a + portion(d, lo);
            out.far = vec2f(f32(lo), f32(hi)) / 65536.0;
        }
        out.a = px(a);
        out.b = px(b);
        var r = prim.r * g.scale;
        if kind == LINE {
            // A line without any width, like a zone's border, is one pixel as the user counts them.
            if prim.r == 0.0 {
                r = least * g.ratio;
            } else {
                alpha *= faint(r, least);
                r = max(r, least);
            }
            if prim.e > 0.0 {
                alpha *= smoothstep(1.8 * g.ratio, 3.6 * g.ratio, prim.e * g.scale);
            }
        } else {
            r = g.inset + 0.5;
            if ((prim.bits >> 2u) & 7u) == OPENING {
                r = max(r, RIM * g.ratio);
            }
            // Too short to have a direction that a float can hold.
            if long < 0.01 {
                alpha = 0.0;
            }
        }
        let across = r + room;
        let line = out.b - out.a;
        let len = length(line);
        let u = select(vec2f(1.0, 0.0), line / max(len, 1e-6), len > 1e-3);
        at = select(out.a, out.b, corner.x > 0.0) + u * corner.x * across + vec2f(-u.y, u.x) * corner.y * across;
        out.more = vec4f(r, 0.0, grow, alpha);
    } else if kind == ARC {
        let radius = f32(prim.b.x) * g.scale;
        let mid = bitcast<f32>(prim.b.y);
        var r = prim.r * g.scale;
        alpha *= faint(r, least);
        r = max(r, least);
        let e = r + room;
        let low = select(-radius, radius * cos(prim.e), prim.e < 1.5707963) - e;
        let side = select(radius, radius * sin(prim.e), prim.e < 1.5707963) + e;
        let p = vec2f(select(low, radius + e, corner.x > 0.0), corner.y * side);
        out.a = px(prim.a);
        out.b = vec2f(radius, mid);
        out.more = vec4f(r, prim.e, grow, alpha);
        at = out.a + turn(p, -mid);
    } else {
        let size = vec2f(prim.b) * g.scale;
        out.a = px(prim.a);
        out.b = size;
        out.more = vec4f(corner_radius(prim) * g.scale, prim.e, grow, alpha);
        at = out.a + turn(corner * (size + room), prim.e);
    }
    if alpha > 0.0 {
        out.pos = ndc(at);
    }
    return out;
}

// Distance to the edge in pixels, below zero inside, and how far along a line or arc this is.
fn measure(s: Shape) -> vec2f {
    let p = (s.pos.xy - g.half) / vec2f(g.flip, 1.0) - s.a;
    let kind = s.bits & 3u;
    if kind == ARC {
        // Turned so the middle of the arc points along x.
        let q = turn(p, s.b.y);
        let half = s.more.y;
        let angle = atan2(q.y, q.x);
        let along = clamp(angle / half * 0.5 + 0.5, 0.0, 1.0);
        if abs(angle) <= half {
            return vec2f(abs(length(q) - s.b.x) - s.more.x, along);
        }
        let end = vec2f(cos(half), sin(half) * select(-1.0, 1.0, q.y > 0.0)) * s.b.x;
        return vec2f(length(q - end) - s.more.x, along);
    }
    if kind == BOX {
        let r = min(s.more.x, min(s.b.x, s.b.y));
        let q = abs(turn(p, -s.more.y)) - s.b + r;
        return vec2f(length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - r, 0.0);
    }
    let d = s.b - s.a;
    let len = dot(d, d);
    let t = select(0.0, clamp(dot(p, d) / len, 0.0, 1.0), len > 0.0);
    let off = p - d * t;
    if kind == LINE {
        return vec2f(length(off) - s.more.x, t);
    }
    // An edge: the filled side is on the left, and only as deep as the triangles stop short.
    let side = (d.x * p.y - d.y * p.x) / max(sqrt(len), 1e-6);
    let past = (t == 0.0 && dot(p, d) < 0.0) || (t == 1.0 && dot(p, d) > len);
    var inner = side;
    if past {
        let sharp = (s.bits & select(64u, 32u, t == 0.0)) != 0u;
        // Past an end that turns inwards the filled side carries on. The next edge covers the rest of the corner.
        inner = select(1.0, -1.0, sharp || side < 0.0) * length(off);
    }
    return vec2f(select(-inner, 1e3, inner > s.more.x + 0.5), t);
}

fn channel(paint: f32) -> vec4f {
    let c = u32(paint);
    return vec4f(vec4u(c) == vec4u(0u, 1u, 2u, 3u));
}
