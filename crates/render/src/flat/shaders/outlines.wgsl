// Letters of a sheet by their outlines, which `letters/packed.rs` describes. How much of each pixel a letter covers is
// worked out from its curves, so nothing is lost however large or small it is drawn.

@group(1) @binding(0) var outlines: texture_2d<i32>;

const LETTER = 128u;
// Numbers to the size of the font, as they are packed.
const EM_PARTS = 8000.0;
// Places in front of the curves for each letter, and its bands: where the lowest starts, and how high each is.
const HEAD = 6u;
const LOWEST = -0.25;
const HIGH = 0.075;

fn packed_at(i: u32) -> vec4i {
    return textureLoad(outlines, vec2u(i % 1024u, i / 1024u), 0);
}

// The four corners of the box around a letter, with a pixel to spare. `lean` is how far it leans for each step up.
fn cover_letter(vertex: u32, prim: Prim, lean: f32) -> Shape {
    var out: Shape;
    let number = prim.bits >> 8u;
    let box = vec4f(packed_at(HEAD * number)) / EM_PARTS;
    let start = packed_at(HEAD * number + 1u);
    let tall = prim.r * g.scale;
    out.a = px(prim.a);
    out.b = vec2f(prim.b) * g.scale;
    out.bits = prim.bits;
    out.pos = NEVER;
    out.far = vec2f(0.0, 1.0);
    let alpha = smoothstep(1.8 * g.ratio, 3.6 * g.ratio, prim.e * g.scale);
    out.more = vec4f(tall, lean, f32(start.x + start.y * 32768), alpha);
    let wide = length(out.b);
    if alpha > 0.0 && wide > 0.0 {
        let u = out.b / wide;
        let up = select(box.y * tall - 1.0, box.w * tall + 1.0, vertex > 1u);
        let along = select(box.x * wide - 1.0, box.z * wide + 1.0, (vertex & 1u) == 1u) + lean * up;
        out.pos = ndc(out.a + u * along - vec2f(-u.y, u.x) * up);
    }
    return out;
}

// How far along a curve that rises from y0 to y1 is `up`, all counted from y0.
fn along_curve(up: f32, bend: f32, high: f32) -> f32 {
    let root = sqrt(max(bend * bend + (high - 2.0 * bend) * up, 0.0));
    return clamp(up / max(bend + root, 1e-6), 0.0, 1.0);
}

// The part of a pixel's width that lies left of a line, on average between two places on it.
fn part_left(a: f32, b: f32) -> f32 {
    if min(a, b) >= 1.0 || max(a, b) <= 0.0 || abs(b - a) < 0.01 {
        return clamp((a + b) * 0.5, 0.0, 1.0);
    }
    let ends = vec2f(a, b);
    let sums = select(ends - 0.5, max(ends, vec2f(0.0)) * max(ends, vec2f(0.0)) * 0.5, ends < vec2f(1.0));
    return (sums.y - sums.x) / (b - a);
}

// How much of this pixel the letter covers: what lies left of each curve that rises, less what lies left of each that falls.
fn letter_covers(s: Shape) -> f32 {
    let p = (s.pos.xy - g.half) / vec2f(g.flip, 1.0) - s.a;
    let wide = length(s.b);
    let u = s.b / wide;
    // The lower left corner of the pixel, in pixels from where the letter starts.
    let left = dot(p, u) - 0.5;
    let low = -dot(p, vec2f(-u.y, u.x)) - 0.5;
    let size = vec2f(wide, s.more.x) / EM_PARTS;
    var covered = 0.0;
    var i = u32(s.more.z);
    let bands = clamp((vec2f(low, low + 1.0) / s.more.x - LOWEST) / HIGH, vec2f(0.0), vec2f(15.0));
    let band = u32(bands.x);
    // The curves of a band come with those of the band above it.
    if u32(bands.y) <= band + 1u {
        i += u32(packed_at(HEAD * (s.bits >> 8u) + 2u + band / 4u)[band % 4u]);
    }
    // No letter has more curves than this.
    for (var n = 0; n < 512; n++) {
        var ends = vec4f(packed_at(i));
        i += 2u;
        // From its lower end on, for a while.
        let rises = ends.y > ends.x;
        ends = select(ends.yxwz, ends, rises);
        let start = ends.x * size.y - low;
        if start >= 1.0 {
            break;
        }
        let high = (ends.y - ends.x) * size.y;
        if start + high <= 0.0 {
            continue;
        }
        let rise = vec2f(max(-start, 0.0), min(1.0 - start, high));
        let here = select(rise.x - rise.y, rise.y - rise.x, rises);
        let lean = s.more.y * (rise + ends.x * size.y) - left;
        let x = ends.zw * size.x;
        // Most pixels lie wholly on one side.
        if max(x.x, x.y) + max(lean.x, lean.y) <= 0.0 {
            continue;
        }
        if min(x.x, x.y) + min(lean.x, lean.y) >= 1.0 {
            covered += here;
            continue;
        }
        let past = vec2f(packed_at(i - 1u).xy);
        let bend = (past.x - ends.x) * size.y;
        let t = vec2f(along_curve(rise.x, bend, high), along_curve(rise.y, bend, high));
        let at = mix(mix(x.xx, past.yy * size.x, t), mix(past.yy * size.x, x.yy, t), t) + lean;
        covered += here * part_left(at.x, at.y);
    }
    return min(abs(covered), 1.0);
}
