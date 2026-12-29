// The ways copper is drawn in the colours of its nets. Patterns are fixed to the board, so they move with it.

const SOLID = 0u;
const CHECKS = 1u;
const STRIPES = 2u;
const OUTLINE = 3u;
const CENTRE = 4u;

// Pixels across an outline, and how much of its width a centre line has.
const OUTLINE_WIDTH = 1.8;
const CENTRE_WIDTH = 0.3;

fn style() -> u32 {
    return u32(g.pattern.x);
}

// How much of a pixel is on the first half of what repeats, so many pixels from where that starts.
fn half_on(at: f32, repeats: f32) -> f32 {
    let from_middle = abs(fract(at / repeats + 0.25) - 0.5) * repeats;
    return clamp(repeats * 0.25 - from_middle + 0.5, 0.0, 1.0);
}

// How strongly a pattern shows at a pixel. `leans_back` turns stripes the other way.
fn patterned(pos: vec2f, leans_back: bool) -> f32 {
    let p = (pos - g.half) / vec2f(g.flip, 1.0) + g.pattern.zw;
    if style() == CHECKS {
        let on = vec2f(half_on(p.x, g.pattern.y), half_on(p.y, g.pattern.y));
        return on.x * on.y + (1.0 - on.x) * (1.0 - on.y);
    }
    if style() == STRIPES {
        return half_on(p.x + select(p.y, -p.y, leans_back), g.pattern.y);
    }
    return 1.0;
}

// A net's colour on one of its solids, whose edge is `d` pixels away.
fn styled(s: Shape, d: f32, colour: vec3f) -> vec4f {
    let is_edge = ((s.bits >> 2u) & 7u) == AREA;
    let inside = clamp(0.5 - d, 0.0, 1.0);
    if style() == SOLID {
        return vec4f(colour, 1.0) * clamp(0.5 - d - s.paint.z, 0.0, 1.0);
    }
    if style() == OUTLINE {
        // Solids lie over each other, and only the line round all of them is wanted. So the strength says two things:
        // up to a half how much of the pixel is covered, and above that how much is further in than the line.
        let core = clamp(0.5 - d - OUTLINE_WIDTH * g.ratio, 0.0, 1.0);
        return select(vec4f(colour * inside, inside * 0.5 + core * 0.5), vec4f(0.0), is_edge);
    }
    if style() == CENTRE {
        let kind = s.bits & 3u;
        let half = select(s.more.x, min(s.b.x, s.b.y), kind == BOX);
        let line = clamp(0.5 - d - half * (1.0 - CENTRE_WIDTH), 0.0, 1.0);
        return select(vec4f(colour, 1.0) * line, vec4f(0.0), kind == EDGE);
    }
    // On a line that runs their way stripes would look like lines along it, so there they lean the other way.
    let run = s.b - s.a;
    let is_along = (s.bits & 3u) == LINE && run.x * run.y < -0.2 * dot(run, run);
    return vec4f(colour, 1.0) * inside * patterned(s.pos.xy, is_along);
}

// The same on the inside of a filled area. Of a pad with an odd shape that is further in than its line, and copper areas
// have neither a line nor a middle.
fn styled_area(v: Area, colour: vec3f) -> vec4f {
    if style() == OUTLINE {
        return vec4f(colour, 1.0) * select(1.0, 0.0, ((v.bits >> 2u) & 7u) == AREA);
    }
    return vec4f(colour, 1.0) * select(patterned(v.pos.xy, false), 0.0, style() == CENTRE);
}

// What a picture of coloured copper holds: colour and how much of the pixel has it. `cover` is how much of it the layer
// has, as weaker copper has a weaker line.
fn tint_of(t: vec4f, cover: f32) -> vec4f {
    if style() != OUTLINE {
        return t;
    }
    let line = 1.0 - clamp(t.a * 2.0 / cover - 1.0, 0.0, 1.0);
    return vec4f(t.rgb, min(t.a * 2.0, cover)) * line;
}
