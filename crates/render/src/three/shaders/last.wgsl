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
