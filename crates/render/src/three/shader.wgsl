// Places are in millimetres from the camera's centre, with x and y as on the board and z up.
// Board places are whole nanometres, and the centre is taken away before anything becomes a float.
//
// Flat things are first drawn as plain cover into channels of a picture, each at its own height as the
// camera sees it. The faces of the board then read those channels and decide what every pixel is made of.

struct Globals {
    // These take a place to clip space.
    x: vec4f,
    y: vec4f,
    z: vec4f,
    w: vec4f,
    // The camera's centre in whole nanometres from the scene's origin, and what is left over.
    centre: vec2i,
    part: vec2f,
    // Half the picture in pixels.
    half: vec2f,
    // The height of the camera's centre.
    height: f32,
    ratio: f32,
    // The viewer's place, or with a last number of zero the way towards them.
    eye: vec4f,
    // What lies this way of the cut is gone: x, y, z, and how far off the cut is.
    cut: vec4f,
    // Where the height map starts, and one over how wide it is.
    map: vec4f,
    // One texel of the height map in millimetres, how strong its shade is, how far the light has come, and a net is lit.
    more: vec4f,
    // From places to the grid of distances: offset and scale.
    field: vec4f,
    // Faces of the board: top and bottom, then the bare laminate's.
    faces: vec4f,
    // How far parts on the top and on the bottom are lifted when it is pulled apart.
    lift: vec4f,
    ground: vec4f,
    // Mask and printing, top and bottom, the finish, copper, laminate, lit copper, selected, hovered.
    paints: array<vec4f, 10>,
    // Each slab: top, bottom, kind and which copper it is or lies below.
    slabs: array<vec4f, 80>,
    // How many slabs there are, how many copper layers, how far apart it is pulled from 0 to 1, and whether mask shows.
    counts: vec4f,
    // The colour of each copper layer when pulled apart.
    layers: array<vec4f, 32>,
    // The top and bottom of each copper layer.
    levels: array<vec4f, 32>,
    // Along the cut: where the rows start, and one over how long they are.
    rows: vec4f,
    // How strongly lit nets and results show, and from one contour line of those to the next.
    paint: vec4f,
    // The board as the 2D canvas has it, and the colours of results. These are kept as they are written.
    board: vec4f,
    ramp: array<vec4f, 5>,
}

override CUT: bool = false;

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(0) @binding(2) var field: texture_2d_array<f32>;

const PI = 3.14159265;

fn mm(p: vec2i) -> vec2f {
    return (vec2f(p - g.centre) - g.part) * 1e-6;
}

fn clip(p: vec3f) -> vec4f {
    let q = vec4f(p, 1.0);
    return vec4f(dot(g.x, q), dot(g.y, q), dot(g.z, q), dot(g.w, q));
}

fn gone(p: vec3f) -> bool {
    return CUT && dot(g.cut.xyz, p) > g.cut.w;
}

// Where the line of sight through a pixel meets a height, and how far that moves for each pixel.
struct Spot {
    at: vec2f,
    shift: mat2x2f,
}

fn spot(ndc: vec2f, z: f32) -> Spot {
    let a = g.x - g.w * ndc.x;
    let b = g.y - g.w * ndc.y;
    let r = -vec2f(a.z * z + a.w, b.z * z + b.w);
    var det = a.x * b.y - a.y * b.x;
    det = select(det, 1e-20, abs(det) < 1e-20);
    // The inverse of the two rows, column by column.
    let i = mat2x2f(vec2f(b.y, -b.x), vec2f(-a.y, a.x)) * (1.0 / det);
    let at = i * r;
    let w = dot(g.w, vec4f(at, z, 1.0));
    // Made in one piece, since on Direct3D naga 31 loses a matrix of two rows that is written into a structure.
    return Spot(at, mat2x2f(i[0] * (w / g.half.x), i[1] * (w / g.half.y)));
}

fn moves(p: vec2f, z: f32) -> mat2x2f {
    let c = clip(vec3f(p, z));
    return spot(c.xy / max(c.w, 1e-4), z).shift * (1.0 + slot.coarse);
}

// How much of the board a pixel covers, the long way and the short way.
fn foot(m: mat2x2f) -> vec2f {
    let a = dot(m[0], m[0]) + dot(m[1], m[1]);
    let d = abs(determinant(m));
    let long = sqrt(max((a + sqrt(max(a * a - 4.0 * d * d, 0.0))) * 0.5, 1e-20));
    let short = d / long;
    // Nearly level with the viewer it would have no end.
    return vec2f(min(long, 16.0 * short), short);
}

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

const RELIEF = 0.32;

@group(2) @binding(0) var paints: texture_2d_array<f32>;

fn decoded(c: vec3f) -> vec3f {
    return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}

// Results over what is there. No light falls on them, or they would not mean what their scale says.
fn painted(pos: vec2f, d: vec4u, copper: f32, was: vec4f) -> vec4f {
    if d.x == 255u {
        return was;
    }
    let uv = pos / g.half * 0.5;
    var c = textureSampleLevel(paints, smooth_sampler, uv, i32(d.x), 0.0);
    if c.a < 0.01 {
        // At the edge of the board the middle of a pixel may lie just past the last square.
        let one = 0.5 / g.half;
        for (var i = 0; i < 4; i++) {
            c += textureSampleLevel(paints, smooth_sampler, uv + (vec2f(vec2i(i & 1, i >> 1)) * 2.0 - 1.0) * one, i32(d.x), 0.0);
        }
        if c.a < 0.01 {
            return was;
        }
    }
    let there = min(c.a * 4.0, 1.0) * g.paint.y;
    let colour = decoded(c.rgb / c.a);
    if d.y > 0u {
        return mix(was, vec4f(colour, mix(1.0, max(copper, f32(d.z) / 255.0), g.counts.z)), there);
    }
    let shine = read(vec2i(pos), d.w) * there;
    return vec4f(mix(was.rgb, colour, shine), max(was.a, shine));
}

@fragment
fn face_fragment(b: Board) -> @location(0) vec4f {
    if gone(b.at) {
        discard;
    }
    let px = vec2i(b.pos.xy);
    let side = b.look.x;
    let hole = read(px, b.a.w);
    if hole >= 0.996 {
        discard;
    }
    let under = select(1u, 0u, side > 0.0);
    let copper = plain_copper(b);
    let open = read(px, b.a.y);
    let bare = select(1.0, open, b.a.y != 255u);
    // Printing on what is to be soldered is left out when boards are made.
    let silk = read(px, b.a.z) * (1.0 - open);
    let mask = g.paints[MASK_TOP + under].rgb;
    let laminate = g.paints[LAMINATE].rgb;
    let up = vec3f(0.0, 0.0, side);
    let apart = g.counts.z;
    var n = up;
    var colour = vec3f(0.0);
    if apart < 1.0 {
        let shadow = shade(b.at, vec3f(0.0), side);

        // Copper pushes the mask up, and its rounded edge catches the light.
        if b.b.y != 255u {
            let m = spot(ndc(b.pos.xy), b.at.z).shift;
            // The edge is 30 um wide, or as wide as the pixels around this one that are looked at.
            let r = 0.03 / foot(m).x;
            let s = slope(px, b.b.y, clamp(r, 1.0, 8.0));
            let steep = length(s) * RELIEF * smoothstep(0.5, 1.5, r);
            // From pixels back to the board. Pictures count down, so y turns over.
            let t = vec2f(s.x * m[1].y + s.y * m[0].y, -s.x * m[1].x - s.y * m[0].x) * sign(determinant(m));
            n = normalize(vec3f(-t / max(length(t), 1e-9) * steep, side));
        }

        let finish = g.paints[FINISH];
        // Mask over laminate, and over copper where it looks brighter.
        let over = mask * mix(0.62, 1.16, copper);
        let coat = lit(Stuff(over, 0.0, 0.34, n), b.at, side, shadow);
        let metal = lit(Stuff(finish.rgb, 1.0, finish.a, n), b.at, side, shadow);
        let board = lit(Stuff(laminate, 0.0, 0.7, up), b.at, side, shadow);
        // Where the side of a pad shows, it is darker than its top.
        let foot = read(px, b.b.x) * (1.0 - copper);
        let plain = mix(board, metal, copper);
        colour = mix(coat, mix(plain, metal * 0.45, foot * step(0.5, bare)), bare);
        let paste = read(px, b.b.z);
        if paste > 0.0 {
            let grain = fract(sin(dot(floor((b.at.xy + mm_centre()) * 22.0), vec2f(12.99, 78.23))) * 43758.5);
            colour = mix(colour, lit(Stuff(vec3f(0.40, 0.41, 0.42) * (0.92 + 0.16 * grain), 0.35, 0.65, up), b.at, side, shadow), paste);
        }
        // A covered hole is a dimple in the mask.
        let dimple = read(px, b.b.w);
        colour = mix(colour, coat * 0.55, dimple * (1.0 - bare));
        colour = mix(colour, lit(Stuff(g.paints[SILK_TOP + under].rgb, 0.0, 0.8, n), b.at, side, shadow), silk);
    }

    var alpha = 1.0;
    if apart > 0.0 {
        let c = sheet(b, copper, silk);
        colour = mix(colour, c.rgb, apart);
        alpha = mix(1.0, c.a, apart);
    }
    if g.more.w > 0.0 {
        let c = gilded(b, colour, alpha);
        colour = c.rgb;
        alpha = c.a;
    }
    let c = painted(b.pos.xy, b.d, copper, vec4f(tone(colour), alpha));
    alpha = c.a * (1.0 - hole);
    return vec4f(c.rgb * alpha, alpha);
}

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

// Squares of results, each drawn at the height of its layer into the picture of a face.
struct Tile {
    @location(0) at: vec2i,
    @location(1) side: i32,
    @location(2) values: vec4f,
}

struct Painted {
    @builtin(position) pos: vec4f,
    @location(0) place: vec2f,
    @location(1) @interpolate(flat) values: vec4f,
}

@vertex
fn tile_vertex(@builtin(vertex_index) vertex: u32, tile: Tile) -> Painted {
    var out: Painted;
    let corner = vec2f(f32(vertex & 1u), f32(vertex >> 1u));
    let side = f32(tile.side) * 1e-6;
    let at = mm(tile.at);
    // A little wider than it is, or cracks would show where small squares meet the side of a large one.
    let pixel = max(dot(g.w, vec4f(at, slot.z, 1.0)), 1e-4) / (length(g.x.xyz) * g.half.x);
    out.place = corner + (corner - 0.5) * 0.05 * pixel / side;
    out.pos = clip(vec3f(at + out.place * side, slot.z));
    out.pos.z = 0.5 * out.pos.w;
    out.values = tile.values;
    return out;
}

// The same colours, lines and mixing as in `paint_fragment` of the 2D canvas.
@fragment
fn tile_fragment(s: Painted) -> @location(0) vec4f {
    let v = s.values;
    let ends = mix(v.xz, v.yw, s.place.x);
    let value = mix(ends.x, ends.y, s.place.y);
    let slope = length(vec2f(dpdx(value), dpdy(value)));
    var cover = 1.0;
    if slot.kinds[0].z < 255.0 {
        let id = u32(slot.kinds[0].z);
        cover = textureSampleLevel(slots, smooth_sampler, s.pos.xy * (1.0 + slot.coarse) / (2.0 * g.half), i32(id / 4u), 0.0)[id % 4u];
        cover = min(cover * slot.kinds[0].w, 1.0);
    }
    let step = clamp(value, 0.0, 1.0) * 4.0;
    let first = min(u32(step), 3u);
    var colour = mix(g.ramp[first].rgb, g.ramp[first + 1u].rgb, step - f32(first));
    if g.paint.z > 0.0 {
        let ratio = g.ratio / (1.0 + slot.coarse);
        let apart = g.paint.z / max(slope, 1e-9);
        let off = abs(fract(value / g.paint.z + 0.5) - 0.5) * apart;
        let line = clamp(0.55 * ratio + 0.5 - off, 0.0, 1.0) * smoothstep(3.0, 8.0, apart / ratio);
        colour = mix(colour, vec3f(1.0), line * 0.5);
    }
    if slot.kinds[0].y > 0.0 {
        return vec4f(mix(g.board.rgb, colour, slot.kinds[0].x), 1.0);
    }
    let a = cover * slot.kinds[0].x;
    return vec4f(colour * a, a);
}

struct Section {
    @builtin(position) pos: vec4f,
    @location(0) at: vec3f,
    // Along the cut from the origin of the scene, and the height as the board is made.
    @location(1) along: f32,
}

@vertex
fn section_vertex(@builtin(vertex_index) vertex: u32) -> Section {
    var out: Section;
    let t = vec2f(f32(vertex & 1u), f32(vertex >> 1u));
    let along = g.rows.x + t.x * g.rows.y;
    let z = mix(g.slabs[u32(g.counts.x) - 1u].y, g.slabs[0].x, t.y);
    let c = mm_centre();
    // The cut stands across x or across y.
    let across = g.cut.w * (g.cut.x + g.cut.y);
    let x = abs(g.cut.x) > 0.5;
    out.at = vec3f(select(along - c.x, across, x), select(across, along - c.y, x), z - g.height);
    out.along = t.x;
    out.pos = clip(out.at);
    return out;
}

fn row(along: f32, i: u32) -> vec4f {
    let wide = i32(textureDimensions(rows).x);
    let x = clamp(along, 0.0, 1.0) * f32(wide) - 0.5;
    let a = clamp(i32(floor(x)), 0, wide - 1);
    return mix(textureLoad(rows, vec2i(a, i32(i)), 0), textureLoad(rows, vec2i(min(a + 1, wide - 1), i32(i)), 0), fract(x));
}

@fragment
fn section_fragment(s: Section) -> @location(0) vec4f {
    let z = s.at.z + g.height;
    let tall = max(abs(dpdx(s.at.z)) + abs(dpdy(s.at.z)), 1e-6);
    let n = u32(g.counts.x);
    let layers = u32(g.counts.y);
    let board = row(s.along, layers * 2u);
    let copper = vec3f(0.80, 0.42, 0.24);
    let laminate = g.paints[LAMINATE].rgb;
    var sum = vec4f(0.0);
    // How much of it is lit copper.
    var gold = 0.0;
    for (var i = 0u; i < n; i++) {
        let slab = g.slabs[i];
        // No layer ever gets thinner than a pixel, or it would come and go.
        let half = max((slab.x - slab.y) * 0.5, select(0.0, tall * 0.5, slab.z == 1.0));
        let middle = (slab.x + slab.y) * 0.5;
        let share = clamp((min(z + tall * 0.5, middle + half) - max(z - tall * 0.5, middle - half)) / tall, 0.0, 1.0);
        if share <= 0.0 {
            continue;
        }
        let which = u32(slab.w);
        var here = vec4f(0.0);
        var shine = 0.0;
        if slab.z == 1.0 {
            let r = row(s.along, which);
            let outer = which == 0u || which + 1u == layers;
            // Between outer copper the mask fills in, between inner copper the resin does.
            var fill = vec4f(laminate * 0.92, 1.0);
            if outer {
                let up = which == 0u;
                let open = max(select(board.z, board.y, up), 1.0 - g.counts.w);
                // It is as high here as over copper, since the face of the board is drawn flat too.
                fill = vec4f(g.paints[select(1u, 0u, up)].rgb * 1.1, 1.0 - open);
            }
            let c = max(r.x, r.y) * (1.0 - r.z);
            here = mix(fill, vec4f(copper, 1.0), c);
            here.a *= 1.0 - r.z;
            shine = r.w;
        } else if slab.z == 0.0 {
            // Mask closes the holes of vias.
            let up = i == 0u;
            let open = max(select(board.z, board.y, up), 1.0 - g.counts.w);
            here = vec4f(g.paints[select(1u, 0u, up)].rgb * 1.1, 1.0 - open);
        } else {
            let r = row(s.along, layers + which);
            // Bundles of glass show as faint lines, a little more in a core.
            let at = (z - slab.y) / max(slab.x - slab.y, 1e-6);
            let bundles = max(round((slab.x - slab.y) / 0.11), 1.0);
            let glass = smoothstep(0.55, 0.95, abs(sin(at * bundles * PI)));
            let fade = clamp(0.055 / tall - 0.4, 0.0, 1.0);
            let tint = select(0.90, 1.0, slab.z == 2.0) * (1.0 + 0.07 * glass * fade - 0.03 * fade);
            here = vec4f(mix(laminate * tint, copper, r.y), 1.0 - r.z);
            shine = r.w * r.y;
        }
        let left = here.a * share * (1.0 - sum.a * step(0.999, sum.a));
        sum += vec4f(here.rgb, 1.0) * left;
        gold += shine * left;
    }
    let a = min(sum.a, 1.0) * board.x;
    if a < 0.004 {
        discard;
    }
    let colour = sum.rgb / max(sum.a, 1e-4);
    let lit = mix(veiled(colour * bright(s.at)), g.paints[LIT].rgb, gold / max(sum.a, 1e-4) * g.paint.x);
    return vec4f(tone(lit) * a, a);
}

@fragment
fn picked_fragment(p: Part) -> @location(0) vec4f {
    if gone(p.at) {
        discard;
    }
    return vec4f(p.more.z, 1.0 - p.more.z, 0.0, 0.0);
}

struct Last {
    // Kept for the 2D picture below, encoded already, picked out, and pixels in a line.
    fade: f32,
    encode: f32,
    picked: f32,
    line: f32,
    // The size of the target, which has more pixels than the picture in low quality.
    whole: vec4f,
}

@group(1) @binding(5) var picture: texture_2d<f32>;
@group(1) @binding(6) var picked: texture_2d<f32>;
@group(1) @binding(7) var<uniform> last: Last;

fn encoded(c: vec3f) -> vec3f {
    return select(1.055 * pow(max(c, vec3f(0.0)), vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308));
}

@fragment
fn last_fragment(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let uv = pos.xy / last.whole.xy;
    var c = textureSampleLevel(picture, smooth_sampler, uv, 0.0).rgb;
    if last.picked > 0.0 {
        let one = 1.0 / vec2f(textureDimensions(picked));
        let here = textureSampleLevel(picked, smooth_sampler, uv, 0.0).xy;
        var near = here;
        for (var ring = 1; ring <= 2; ring++) {
            for (var i = 0; i < 12; i++) {
                let a = (f32(i) + 0.5 * f32(ring)) / 12.0 * 2.0 * PI;
                near = max(near, textureSampleLevel(picked, smooth_sampler, uv + vec2f(cos(a), sin(a)) * one * last.line * 0.5 * f32(ring), 0.0).xy);
            }
        }
        // A line around it, and the faintest tint on it.
        let line = clamp(near - here, vec2f(0.0), vec2f(1.0));
        c = mix(c, g.paints[HOVERED].rgb, max(line.y * 0.9, here.y * 0.05) * (1.0 - here.x));
        c = mix(c, g.paints[SELECTED].rgb, max(line.x, here.x * 0.13));
    }
    if last.encode > 0.0 {
        c = encoded(c);
    }
    return vec4f(c * last.fade, last.fade);
}
