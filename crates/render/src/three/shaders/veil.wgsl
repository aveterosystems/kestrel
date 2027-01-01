// What stands in the air: a field on a plane, and the doughnut something radiates in. The board shows through both.
struct Veil {
    @location(0) at: vec4f,
    @location(1) more: vec4f,
}

struct Haze {
    @builtin(position) pos: vec4f,
    @location(0) at: vec3f,
    @location(1) normal: vec3f,
    @location(2) value: f32,
}

@vertex
fn veil_vertex(v: Veil) -> Haze {
    var out: Haze;
    let lift = max(v.at.w, 0.0) * g.lift.x + max(-v.at.w, 0.0) * g.lift.y;
    out.at = v.at.xyz - vec3f(mm_centre(), g.height - lift);
    out.pos = clip(out.at);
    out.normal = v.more.xyz;
    out.value = v.more.w;
    return out;
}

// A line where `off` is zero, as wide in any picture.
fn hairline(off: f32, slope: f32) -> f32 {
    return clamp(0.55 * g.ratio + 0.5 - abs(off) / max(slope, 1e-9), 0.0, 1.0);
}

// The colours of the scale, clear where there is hardly any field.
@fragment
fn field_fragment(h: Haze) -> @location(0) vec4f {
    let slope = fwidth(h.value);
    let value = clamp(h.value, 0.0, 1.0);
    let step = value * 4.0;
    let first = min(u32(step), 3u);
    var colour = mix(g.ramp[first].rgb, g.ramp[first + 1u].rgb, step - f32(first));
    var there = 0.72 * smoothstep(0.0, 0.3, value);
    if g.paint.w > 0.0 {
        let part = value / g.paint.w;
        let line = hairline((fract(part + 0.5) - 0.5) * g.paint.w, slope) * smoothstep(0.02, 0.1, value);
        // Lines that run into each other would only be a stain.
        let clear = smoothstep(3.0, 8.0, g.paint.w / max(slope, 1e-9) / g.ratio);
        colour = mix(colour, vec3f(1.0), 0.5 * line * clear);
        there = mix(there, 0.85, line * clear * 0.6);
    }
    return vec4f(decoded(colour) * there, there);
}

// One colour, denser at its rim, with a line round it where it is strongest.
@fragment
fn doughnut_fragment(h: Haze) -> @location(0) vec4f {
    let line = hairline(h.value, fwidth(h.value));
    let rim = 1.0 - abs(dot(normalize(h.normal), towards_eye(h.at)));
    let there = max(0.10 + 0.34 * rim * rim * rim, 0.9 * line);
    return vec4f(g.paints[SELECTED].rgb * there, there);
}

