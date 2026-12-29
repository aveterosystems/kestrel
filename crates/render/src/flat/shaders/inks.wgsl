// Connections still to route, which take the colours of their nets.
const ROUTE = 143.0;
const LIT_ROUTE = 144.0;
// Below this are the colours of layers. Copper that is not on the board yet has them, and a net if that has a colour.
const LAYERS = 132.0;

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
    // Crosses stay in the scene, so only here is it known how large a pixel is to the user.
    let grow = ink.grow * select(1.0, g.ratio, ((prim.bits >> 2u) & 7u) == UNPLACED);
    // A line with no width of its own is as wide as its pixels say.
    var out = cover(vertex, prim, grow + ink.line, s, select(0.5, 0.0, prim.r == 0.0));
    out.more.z = grow;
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
    if s.paint.z < 0.0 {
        // Stripes at a slant, which stay where they are on the thing as the view moves.
        let at = (s.pos.xy - g.half) / vec2f(g.flip, 1.0) - s.a;
        // On a line that runs their way they would look like lines along it, so there they lean the other way.
        let run = s.b - s.a;
        let is_along = (s.bits & 3u) == LINE && run.x * run.y < -0.2 * dot(run, run);
        let across = at.x + select(at.y, -at.y, is_along);
        let off = abs(fract(across * 0.7071 / -s.paint.z) - 0.5) * -s.paint.z;
        alpha *= mix(0.2, 1.0, clamp(off - s.paint.z * -0.3 + 0.5, 0.0, 1.0));
    }
    var colour = g.palette[u32(s.paint.x)];
    if s.paint.x == ROUTE || s.paint.x == LIT_ROUTE {
        let own = net_colour(s.bits >> 16u);
        // A colour is darker than white, and was chosen to be seen.
        let strength = min(colour.a * mix(1.0, 1.8, own.a), 1.0);
        colour = vec4f(mix(colour.rgb, own.rgb, own.a), strength);
    } else if s.paint.x < LAYERS && (s.bits >> 16u) != 0u {
        let own = net_colour(s.bits >> 16u);
        // The rim keeps the colour of the layer, as that of copper on the board does.
        let rim = clamp((s.more.x - 1.5 * g.ratio) * 0.5, 0.0, 2.0 * g.ratio);
        colour = vec4f(mix(colour.rgb, own.rgb, own.a * clamp(0.5 - d - rim, 0.0, 1.0)), colour.a);
    }
    return finish(colour.rgb, alpha * colour.a);
}
