struct Slot {
    // Which channel, and nothing in the others.
    paint: vec4f,
    // How strongly each kind of copper shows.
    kinds: array<vec4f, 2>,
    z: f32,
    grow: f32,
    // The copper layers this is about.
    copper: u32,
    // Its place in the grid of distances.
    plane: f32,
    // One when it is drawn at half the size, or zero.
    coarse: f32,
    // One when areas go right up to their edge, as no soft one is drawn on top.
    hard: f32,
    // Where in the picture it is drawn, in pixels.
    corner: vec2f,
}

@group(1) @binding(0) var<uniform> slot: Slot;

const LINE = 0u;
const ARC = 1u;
const BOX = 2u;
const EDGE = 3u;
const AREA = 3u;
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
    // Half width, half angle or turn, strength.
    @location(2) @interpolate(flat) more: vec3f,
    @location(3) @interpolate(flat) bits: u32,
    @location(4) @interpolate(flat) far: vec2f,
}

fn turn(p: vec2f, angle: f32) -> vec2f {
    let c = cos(angle);
    let s = sin(angle);
    return vec2f(p.x * c + p.y * s, p.y * c - p.x * s);
}

fn kind_strength(bits: u32) -> f32 {
    let c = (bits >> 2u) & 7u;
    return slot.kinds[c / 4u][c % 4u];
}

// How far triangles stop short of an edge. The edge itself is drawn softly on top.
fn inset(p: vec2f) -> f32 {
    let f = foot(moves(p, slot.z));
    return min(f.x, 2.5 * f.y) * 0.75 + 24e-6;
}

fn cover(vertex: u32, prim: Prim, s: f32) -> Shape {
    var out: Shape;
    let kind = prim.bits & 3u;
    let corner = vec2f(f32(vertex & 1u), f32(vertex >> 1u)) * 2.0 - 1.0;
    var at: vec2f;
    var strength = s;
    out.bits = prim.bits;
    out.pos = NEVER;
    out.far = vec2f(0.0, 1.0);
    out.a = mm(prim.a);
    if kind == LINE || kind == EDGE {
        out.b = mm(prim.b);
        var ends = vec2f(foot(moves(out.a, slot.z)).x);
        if any(prim.a != prim.b) {
            ends.y = foot(moves(out.b, slot.z)).x;
        }
        var r = prim.r * 1e-6 + slot.grow;
        if kind == LINE {
            if prim.r == 0.0 {
                strength = 0.0;
            }
            if prim.e > 0.0 {
                strength *= smoothstep(1.2 * g.ratio, 2.6 * g.ratio, prim.e * 1e-6 / min(ends.x, ends.y));
            }
        } else {
            r = max(inset(out.a), inset(out.b)) * 1.2;
        }
        let line = out.b - out.a;
        let long = length(line);
        let u = select(vec2f(1.0, 0.0), line / max(long, 1e-9), long > 1e-7);
        if kind == EDGE && long <= 1e-7 {
            strength = 0.0;
        }
        let across = r + select(ends.x, ends.y, corner.x > 0.0) * 1.5;
        at = select(out.a, out.b, corner.x > 0.0) + u * corner.x * across + vec2f(-u.y, u.x) * corner.y * across;
        out.more = vec3f(r, 0.0, strength);
    } else if kind == ARC {
        let radius = f32(prim.b.x) * 1e-6;
        let mid = bitcast<f32>(prim.b.y);
        let r = prim.r * 1e-6 + slot.grow;
        let e = r + foot(moves(out.a, slot.z)).x * 2.0;
        let low = select(-radius, radius * cos(prim.e), prim.e < 1.5707963) - e;
        let side = select(radius, radius * sin(prim.e), prim.e < 1.5707963) + e;
        out.b = vec2f(radius, mid);
        out.more = vec3f(r, prim.e, strength);
        at = out.a + turn(vec2f(select(low, radius + e, corner.x > 0.0), corner.y * side), -mid);
    } else {
        out.b = vec2f(prim.b) * 1e-6 + slot.grow;
        out.more = vec3f(prim.r * 1e-6 + select(0.0, slot.grow, prim.r > 0.0), prim.e, strength);
        at = out.a + turn(corner * (out.b + foot(moves(out.a, slot.z)).x * 1.5), prim.e);
    }
    if strength > 0.0 {
        out.pos = clip(vec3f(at, slot.z));
        out.pos.z = 0.5 * out.pos.w;
    }
    return out;
}

// Distance to the edge, below zero inside, which way that grows, and how far along a line this is.
struct Gap {
    d: f32,
    out: vec2f,
    along: f32,
}

fn gap(s: Shape, p0: vec2f) -> Gap {
    let p = p0 - s.a;
    let kind = s.bits & 3u;
    var o: Gap;
    if kind == ARC {
        let q = turn(p, s.b.y);
        let half = s.more.y;
        let angle = atan2(q.y, q.x);
        o.along = clamp(angle / half * 0.5 + 0.5, 0.0, 1.0);
        let r = length(q);
        if abs(angle) <= half {
            o.d = abs(r - s.b.x) - s.more.x;
            o.out = p / max(r, 1e-9) * select(-1.0, 1.0, r > s.b.x);
            return o;
        }
        let off = q - vec2f(cos(half), sin(half) * select(-1.0, 1.0, q.y > 0.0)) * s.b.x;
        o.d = length(off) - s.more.x;
        o.out = turn(off / max(length(off), 1e-9), -s.b.y);
        return o;
    }
    if kind == BOX {
        let r = min(s.more.x, min(s.b.x, s.b.y));
        let l = turn(p, -s.more.y);
        let q = abs(l) - s.b + r;
        let past = max(q, vec2f(0.0));
        o.d = length(past) + min(max(q.x, q.y), 0.0) - r;
        var n = select(vec2f(0.0, 1.0), vec2f(1.0, 0.0), q.x > q.y);
        if q.x > 0.0 && q.y > 0.0 {
            n = past / max(length(past), 1e-9);
        }
        o.out = turn(n * select(vec2f(-1.0), vec2f(1.0), l >= vec2f(0.0)), s.more.y);
        return o;
    }
    let d = s.b - s.a;
    let len = dot(d, d);
    let t = select(0.0, clamp(dot(p, d) / max(len, 1e-18), 0.0, 1.0), len > 0.0);
    let off = p - d * t;
    let far = length(off);
    o.along = t;
    o.out = off / max(far, 1e-9);
    if kind == LINE {
        o.d = far - s.more.x;
        return o;
    }
    let long = max(sqrt(len), 1e-9);
    let side = (d.x * p.y - d.y * p.x) / long;
    let past = (t == 0.0 && dot(p, d) < 0.0) || (t == 1.0 && dot(p, d) > len);
    var inner = side;
    if past {
        let sharp = (s.bits & select(64u, 32u, t == 0.0)) != 0u;
        inner = select(1.0, -1.0, sharp || side < 0.0) * far;
    }
    o.d = select(-inner, 1e3, inner > s.more.x);
    if !past {
        o.out = vec2f(d.y, -d.x) / long;
    }
    return o;
}

fn ndc(pos: vec2f) -> vec2f {
    return vec2f(pos.x / g.half.x - 1.0, 1.0 - pos.y / g.half.y);
}

// The place on this slot's height that a pixel of it shows.
fn under(pos: vec2f) -> Spot {
    let out = spot(ndc((pos - slot.corner) * (1.0 + slot.coarse)), slot.z);
    return Spot(out.at, out.shift * (1.0 + slot.coarse));
}

// How much of a pixel is covered: a pixel sees a stretch of the board, and a thin line may only fill part of that.
fn covered(s: Shape, m: Gap, shift: mat2x2f) -> f32 {
    let wide = max(length(m.out * shift), 1e-9);
    let thin = select(1.0, 2.0 * s.more.x / wide, (s.bits & 3u) < BOX);
    return clamp(min(0.5 - m.d / wide, thin), 0.0, 1.0);
}

@vertex
fn cover_vertex(@builtin(vertex_index) vertex: u32, prim: Prim) -> Shape {
    let here = prim.mask == 0xffffffffu || (prim.mask & slot.copper) != 0u;
    return cover(vertex, prim, select(0.0, kind_strength(prim.bits), here));
}

@fragment
fn cover_fragment(s: Shape) -> @location(0) vec4f {
    let p = under(s.pos.xy);
    return slot.paint * (covered(s, gap(s, p.at), p.shift) * s.more.z);
}

struct Drill {
    @location(0) a: vec2i,
    @location(1) b: vec2i,
    @location(2) r: f32,
    @location(3) plating: f32,
    @location(4) span: u32,
    @location(5) net: u32,
}

// A hole, or with `grow` the copper around it as well. Bare holes have none.
@vertex
fn drill_vertex(@builtin(vertex_index) vertex: u32, h: Drill) -> Shape {
    let via = (h.net >> 31u) == 1u;
    let through = (h.span & slot.copper) == slot.copper;
    let s = select(slot.kinds[0].x, slot.kinds[0].y, via) * select(0.0, 1.0, through && (slot.grow == 0.0 || h.plating > 0.0));
    return cover(vertex, Prim(h.a, h.b, h.r, 0.0, LINE, 0u), s);
}

