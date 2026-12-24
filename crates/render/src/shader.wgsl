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
    // For each layer: channel, strength of items, strength of areas, and half its thinnest line in pixels.
    // For lit copper the last is its place in the grid of distances.
    layers: array<vec4f, 132>,
    palette: array<vec4f, 143>,
    // For painted results: their place among the masks, how strongly they show, and the step between contour lines.
    paint: vec4f,
    ramp: array<vec4f, 5>,
}

@group(0) @binding(0) var<uniform> g: Globals;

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
        out.more = vec4f(prim.r * g.scale, prim.e, grow, alpha);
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

// One layer's copper, as strength without colour. Overlaps keep the strongest, so they never darken.
@vertex
fn mask_vertex(@builtin(vertex_index) vertex: u32, prim: Prim) -> Shape {
    var out = cover(vertex, prim, 0.0, strength(prim.bits, prim.mask), max(0.5, g.layers[(prim.bits >> 8u) & 255u].w));
    out.paint = vec4f(g.layers[(prim.bits >> 8u) & 255u].x, 0.0, 0.0, 0.0);
    return out;
}

@fragment
fn mask_fragment(s: Shape) -> @location(0) vec4f {
    return channel(s.paint.x) * clamp(0.5 - measure(s).x, 0.0, 1.0) * s.more.w;
}

struct Corner {
    @location(0) at: vec2i,
    @location(1) pull: vec2f,
    @location(2) bits: u32,
}

struct Area {
    @builtin(position) pos: vec4f,
    @location(0) @interpolate(flat) paint: vec4f,
    @location(1) @interpolate(flat) bits: u32,
}

@vertex
fn area_vertex(v: Corner) -> Area {
    var out: Area;
    let layer = g.layers[(v.bits >> 8u) & 255u];
    out.paint = vec4f(layer.x, strength(v.bits, 0xffffffffu), layer.w, f32(v.bits >> 16u) / 65535.0);
    out.bits = v.bits;
    out.pos = ndc(px(v.at) + v.pull * 4.0 * g.inset);
    return out;
}

// Pulled in by more than its own width a sliver turns inside out. The soft edges cover those.
fn inside_out(front: bool) -> bool {
    return front == (g.flip > 0.0);
}

@fragment
fn area_fragment(v: Area, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    return channel(v.paint.x) * select(v.paint.y, 0.0, inside_out(front));
}

// The same for lit copper, which appears as the light gets there.
@group(0) @binding(1) var field: texture_2d_array<f32>;
@group(0) @binding(2) var smooth_sampler: sampler;

fn reached(far: f32) -> f32 {
    return clamp((g.front * 1.06 - far) / 0.06, 0.0, 1.0);
}

fn field_far(pos: vec2f, layer: f32) -> f32 {
    let p = (pos - g.half) / vec2f(g.flip, 1.0);
    let size = vec2f(textureDimensions(field));
    return textureSampleLevel(field, smooth_sampler, (p * g.field_scale + g.field_from) / size, i32(layer), 0.0).x;
}

@vertex
fn lit_vertex(@builtin(vertex_index) vertex: u32, prim: Prim) -> Shape {
    var out = cover(vertex, prim, 0.0, strength(prim.bits, 0xffffffffu), 0.5);
    let layer = g.layers[(prim.bits >> 8u) & 255u];
    if ((prim.bits >> 2u) & 7u) != AREA {
        let ends = unpack2x16unorm(prim.mask);
        out.far = vec2f(mix(ends.x, ends.y, out.far.x), mix(ends.x, ends.y, out.far.y));
    }
    out.paint = vec4f(layer.x, layer.w, 0.0, 0.0);
    return out;
}

@vertex
fn glow_vertex(@builtin(vertex_index) vertex: u32, prim: Prim) -> Shape {
    var out = cover(vertex, prim, g.halo, 1.0, 0.5);
    let layer = g.layers[(prim.bits >> 8u) & 255u];
    let ends = unpack2x16unorm(prim.mask);
    out.far = vec2f(mix(ends.x, ends.y, out.far.x), mix(ends.x, ends.y, out.far.y));
    // Every layer's glow shares the first channel, under all the lit copper.
    out.paint = vec4f(0.0, layer.w, 0.0, 0.0);
    return out;
}

@fragment
fn lit_fragment(s: Shape) -> @location(0) vec4f {
    let m = measure(s);
    var far = mix(s.far.x, s.far.y, m.y);
    if ((s.bits >> 2u) & 7u) == AREA {
        far = field_far(s.pos.xy, s.paint.y);
    }
    return channel(s.paint.x) * clamp(0.5 + s.more.z - m.x, 0.0, 1.0) * s.more.w * reached(far);
}

@fragment
fn lit_area_fragment(v: Area, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    var far = v.paint.w;
    if ((v.bits >> 2u) & 7u) == AREA {
        far = field_far(v.pos.xy, v.paint.z);
    }
    return channel(v.paint.x) * select(v.paint.y, 0.0, inside_out(front)) * reached(far);
}

// Marks in one colour, straight onto the picture.
struct Ink {
    @location(6) colour: u32,
    @location(7) grow: f32,
    @location(8) line: f32,
    @location(9) dash: f32,
}

@vertex
fn ink_vertex(@builtin(vertex_index) vertex: u32, prim: Prim, ink: Ink) -> Shape {
    var s = 1.0;
    if prim.mask != 0xffffffffu {
        s = strength(prim.bits, prim.mask);
        // A hole is a hole, however faint its ring.
        if ink.colour >= 132u {
            s = min(s * 1e6, 1.0);
        }
    }
    // A line with no width of its own is as wide as its pixels say.
    var out = cover(vertex, prim, ink.grow + ink.line, s, select(0.5, 0.0, prim.r == 0.0));
    out.more.z = ink.grow;
    out.paint = vec4f(f32(ink.colour), ink.line, ink.dash, 0.0);
    return out;
}

fn finish(colour: vec3f, alpha: f32) -> vec4f {
    if g.linear == 0.0 {
        return vec4f(colour, 1.0) * alpha;
    }
    let low = colour / 12.92;
    let high = pow((colour + 0.055) / 1.055, vec3f(2.4));
    return vec4f(select(high, low, colour <= vec3f(0.04045)), 1.0) * alpha;
}

@fragment
fn ink_fragment(s: Shape) -> @location(0) vec4f {
    let m = measure(s);
    var d = m.x - s.more.z;
    if s.paint.y > 0.0 {
        d = abs(d) - s.paint.y * 0.5;
    }
    var alpha = clamp(0.5 - d, 0.0, 1.0) * s.more.w;
    if s.paint.z > 0.0 {
        let along = m.y * length(s.b - s.a) / s.paint.z;
        alpha *= clamp((0.5 - abs(fract(along * 0.5) * 2.0 - 0.5)) * s.paint.z + 0.5, 0.0, 1.0);
    }
    let colour = g.palette[u32(s.paint.x)];
    return finish(colour.rgb, alpha * colour.a);
}

// Schematic sheets, straight onto the picture. The classes say how thin a line gets, and the mask when the light is there.

// The top bit is for colours from the file: whether it is an area, faded, five bits of strength, then red, green and blue.
// The rest are places in the palette.
fn page_colour(c: u32) -> vec4f {
    let ground = g.palette[135].rgb;
    var out = g.palette[c & 255u];
    if (c & 0x80000000u) != 0u {
        out = vec4f(vec3f(vec3u(c >> 16u, c >> 8u, c) & vec3u(255u)) / 255.0, f32((c >> 24u) & 31u) / 31.0);
        let light = vec3f(0.3, 0.59, 0.11);
        if dot(ground, light) < 0.5 {
            // Files are made for white paper. On a dark ground areas get dark enough to write on, and lines light enough to see.
            let area = (c & 0x40000000u) != 0u;
            let dim = clamp(1.0 - dot(out.rgb, light) / 0.45, 0.0, 1.0) * 0.7;
            out = vec4f(select(mix(out.rgb, vec3f(1.0), dim), mix(ground, out.rgb, 0.22), area), out.a);
        }
    }
    if (c & 0x20000000u) != 0u {
        out = vec4f(mix(out.rgb, ground, 0.5), out.a);
    }
    return vec4f(out.rgb, out.a * g.fade);
}

@vertex
fn page_vertex(@builtin(vertex_index) vertex: u32, prim: Prim, ink: Ink) -> Shape {
    let kind = (prim.bits >> 2u) & 7u;
    var out = cover(vertex, prim, ink.grow * g.ratio, 1.0, g.classes[kind / 4u][kind % 4u]);
    let ends = unpack2x16unorm(prim.mask);
    out.far = vec2f(mix(ends.x, ends.y, out.far.x), mix(ends.x, ends.y, out.far.y));
    out.paint = page_colour(ink.colour);
    return out;
}

@fragment
fn page_fragment(s: Shape) -> @location(0) vec4f {
    let m = measure(s);
    let alpha = clamp(0.5 + s.more.z - m.x, 0.0, 1.0) * s.more.w * reached(mix(s.far.x, s.far.y, m.y));
    return finish(s.paint.rgb, alpha * s.paint.a);
}

@vertex
fn page_area_vertex(@builtin(instance_index) far: u32, v: Corner) -> Area {
    var out: Area;
    out.paint = page_colour(v.bits);
    out.bits = far;
    out.pos = ndc(px(v.at) + v.pull * 4.0 * g.inset);
    return out;
}

@fragment
fn page_area_fragment(v: Area, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let alpha = select(v.paint.a, 0.0, inside_out(front)) * reached(f32(v.bits) / 65535.0);
    return finish(v.paint.rgb, alpha);
}

// Letters.
struct Letter {
    @location(0) at: vec2f,
    @location(1) along: vec2f,
    @location(2) cell: vec4u,
    @location(3) colour: u32,
    @location(4) halo: f32,
}

struct Glyph {
    @builtin(position) pos: vec4f,
    @location(0) at: vec2f,
    @location(1) @interpolate(flat) colour: u32,
    @location(2) @interpolate(flat) size: vec2f,
}

@group(1) @binding(0) var letters: texture_2d<f32>;
@group(1) @binding(1) var letter_sampler: sampler;

const EM = 40.0;
const SPREAD = 0.35;

@vertex
fn letter_vertex(@builtin(vertex_index) vertex: u32, l: Letter) -> Glyph {
    var out: Glyph;
    let corner = vec2f(f32(vertex & 1u), f32(vertex >> 1u));
    let cell = vec4f(l.cell);
    let em = corner * cell.zw / EM - vec2f(0.35, 1.4);
    let p = l.at + l.along * em.x + vec2f(-l.along.y, l.along.x) * em.y;
    out.pos = vec4f(p.x * abs(g.flip) / g.half.x, -p.y / g.half.y, 0.0, 1.0);
    out.at = (cell.xy + corner * cell.zw) / vec2f(textureDimensions(letters));
    out.colour = l.colour;
    out.size = vec2f(length(l.along), l.halo);
    return out;
}

@fragment
fn letter_fragment(l: Glyph) -> @location(0) vec4f {
    let far = (1.0 - textureSampleLevel(letters, letter_sampler, l.at, 0.0).x) * SPREAD * l.size.x;
    let pen = max(l.size.x * 0.072, 0.55);
    let ink = clamp(pen + 0.5 - far, 0.0, 1.0);
    let colour = g.palette[l.colour];
    if l.size.y == 0.0 {
        return finish(colour.rgb, ink * colour.a);
    }
    let reach = min(l.size.y, SPREAD * l.size.x - pen - 1.0);
    let halo = clamp(pen + reach + 0.5 - far, 0.0, 1.0) * 0.8;
    let ground = g.palette[142u];
    let under = finish(ground.rgb, halo);
    return finish(colour.rgb, ink) + under * (1.0 - ink);
}

// Puts up to sixteen layers together, lowest first.
struct Sheet {
    // Colour behind everything, and how much of the picture it hides.
    under: vec4f,
    grid_colour: vec4f,
    // Pixels between grid places, twice: the fine ones and the clear ones. Then the fine ones' strength.
    grid: vec4f,
    // Where the grid goes through, in pixels from the middle.
    grid_at: vec4f,
    // The bare board, when it is the first layer.
    board: vec4f,
    // How many layers. Then whether the grid has lines.
    counts: vec4u,
    colours: array<vec4f, 16>,
}

@group(1) @binding(0) var<uniform> sheet: Sheet;
@group(1) @binding(1) var mask_0: texture_2d<f32>;
@group(1) @binding(2) var mask_1: texture_2d<f32>;
@group(1) @binding(3) var mask_2: texture_2d<f32>;
@group(1) @binding(4) var mask_3: texture_2d<f32>;

@vertex
fn sheet_vertex(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    return vec4f(f32(vertex & 1u) * 4.0 - 1.0, f32(vertex >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// Painted results: squares with a value at each corner, seen through a mask of the copper.
struct Tile {
    @location(0) at: vec2i,
    @location(1) side: i32,
    @location(2) values: vec4f,
}

struct Painted {
    @builtin(position) pos: vec4f,
    @location(0) place: vec2f,
    @location(1) @interpolate(flat) values: vec4f,
    // Pixels along a side.
    @location(2) @interpolate(flat) side: f32,
}

@vertex
fn paint_vertex(@builtin(vertex_index) vertex: u32, tile: Tile) -> Painted {
    var out: Painted;
    let corner = vec2u(vertex & 1u, vertex >> 1u);
    out.pos = ndc(px(tile.at + vec2i(corner) * tile.side));
    out.place = vec2f(corner);
    out.values = tile.values;
    out.side = f32(tile.side) * g.scale;
    return out;
}

@fragment
fn paint_fragment(s: Painted) -> @location(0) vec4f {
    let at = vec2i(s.pos.xy);
    let place = u32(g.paint.x);
    var masks: vec4f;
    switch place / 4u {
        case 0u: { masks = textureLoad(mask_0, at, 0); }
        case 1u: { masks = textureLoad(mask_1, at, 0); }
        case 2u: { masks = textureLoad(mask_2, at, 0); }
        default: { masks = textureLoad(mask_3, at, 0); }
    }
    let alpha = masks[place % 4u] * g.paint.y;
    if alpha <= 0.0 {
        discard;
    }
    let v = s.values;
    let ends = mix(v.xz, v.yw, s.place.x);
    let value = mix(ends.x, ends.y, s.place.y);
    let step = clamp(value, 0.0, 1.0) * 4.0;
    let first = min(u32(step), 3u);
    var colour = mix(g.ramp[first].rgb, g.ramp[first + 1u].rgb, step - f32(first));
    if g.paint.z > 0.0 {
        // How much the value changes from one pixel to the next.
        let slope = length(vec2f(mix(v.y - v.x, v.w - v.z, s.place.y), ends.y - ends.x)) / s.side;
        let apart = g.paint.z / max(slope, 1e-9);
        let off = abs(fract(value / g.paint.z + 0.5) - 0.5) * apart;
        let line = clamp(0.55 * g.ratio + 0.5 - off, 0.0, 1.0) * smoothstep(3.0, 8.0, apart / g.ratio);
        colour = mix(colour, vec3f(1.0), line * 0.5);
    }
    return finish(colour, alpha);
}

fn grid_at(p: vec2f, step: f32, at: vec2f) -> f32 {
    let off = abs(fract((p - at) / step + 0.5) - 0.5) * step;
    let near = clamp(vec2f(0.5 + 0.5 * g.ratio) - off, vec2f(0.0), vec2f(1.0));
    return select(near.x * near.y, max(near.x, near.y) * 0.5, sheet.counts.y == 1u);
}

// Lays the four layers of one mask picture over what is below them.
fn lay(below: vec4f, cover: vec4f, first: u32) -> vec4f {
    var out = below;
    // Most of the picture has nothing on most layers.
    if any(cover > vec4f(0.0)) {
        let a = cover * vec4f(sheet.colours[first].a, sheet.colours[first + 1u].a, sheet.colours[first + 2u].a, sheet.colours[first + 3u].a);
        out = vec4f(sheet.colours[first].rgb * a.x, a.x) + out * (1.0 - a.x);
        out = vec4f(sheet.colours[first + 1u].rgb * a.y, a.y) + out * (1.0 - a.y);
        out = vec4f(sheet.colours[first + 2u].rgb * a.z, a.z) + out * (1.0 - a.z);
        out = vec4f(sheet.colours[first + 3u].rgb * a.w, a.w) + out * (1.0 - a.w);
    }
    return out;
}

@fragment
fn sheet_fragment(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let at = vec2i(pos.xy);
    var out = vec4f(sheet.under.rgb * sheet.under.a, sheet.under.a);
    if sheet.board.a > 0.0 {
        // The bare board lies under everything, and the grid on it.
        let edge = textureLoad(mask_0, at, 0).x * sheet.board.a;
        out = vec4f(mix(out.rgb, sheet.board.rgb, edge), 1.0);
    }
    if sheet.grid_colour.a > 0.0 {
        let p = (pos.xy - g.half) / vec2f(g.flip, 1.0);
        let dots = max(grid_at(p, sheet.grid.x, sheet.grid_at.xy) * sheet.grid.z, grid_at(p, sheet.grid.y, sheet.grid_at.zw));
        out = mix(out, vec4f(sheet.grid_colour.rgb, 1.0), dots * sheet.grid_colour.a);
    }
    if sheet.counts.x > 0u { out = lay(out, textureLoad(mask_0, at, 0), 0u); }
    if sheet.counts.x > 4u { out = lay(out, textureLoad(mask_1, at, 0), 4u); }
    if sheet.counts.x > 8u { out = lay(out, textureLoad(mask_2, at, 0), 8u); }
    if sheet.counts.x > 12u { out = lay(out, textureLoad(mask_3, at, 0), 12u); }
    if out.a <= 0.0 {
        return vec4f(0.0);
    }
    return finish(out.rgb / out.a, out.a);
}
