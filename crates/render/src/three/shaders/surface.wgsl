const RELIEF = 0.32;

// The mask where copper lies under it: a dark one looks clearly lighter there, and a white one a little greyer.
fn over_copper(mask: vec3f) -> vec3f {
    let pale = smoothstep(0.15, 0.5, dot(mask, vec3f(0.25, 0.6, 0.15)));
    return mix(mask * 2.0 + 0.008, mask * 0.78, pale);
}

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
    let open = read(px, b.a.y);
    let bare = select(1.0, open, b.a.y != 255u);
    // Holes of vias go through the mask where it is open.
    let dimple = read(px, b.b.w);
    let hole = max(read(px, b.a.w), dimple * bare);
    if hole >= 0.996 {
        discard;
    }
    let under = select(1u, 0u, side > 0.0);
    let copper = plain_copper(b);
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
        let over = mix(mask * 0.72, over_copper(mask), copper);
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

