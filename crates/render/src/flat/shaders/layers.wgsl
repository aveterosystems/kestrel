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
    // How many layers. Then whether the grid has lines, and how many layers have coloured copper.
    counts: vec4u,
    // What weak copper is mixed with, so that it looks solid. All colours are kept as how far they are from it, as
    // then it costs nothing for each layer.
    behind: vec4f,
    // For each layer, how many times its strength it hides of what is below it.
    hides: array<vec4f, 4>,
    colours: array<vec4f, 16>,
    // The layers that have copper in the colours of its nets, in the order of its pictures.
    tints: vec4u,
    // How much is left of those colours while the rest steps back, and how much of them has gone grey.
    kept: vec4f,
}

@group(1) @binding(0) var<uniform> sheet: Sheet;
@group(1) @binding(1) var mask_0: texture_2d<f32>;
@group(1) @binding(2) var mask_1: texture_2d<f32>;
@group(1) @binding(3) var mask_2: texture_2d<f32>;
@group(1) @binding(4) var mask_3: texture_2d<f32>;
@group(1) @binding(5) var tint_0: texture_2d<f32>;
@group(1) @binding(6) var tint_1: texture_2d<f32>;
@group(1) @binding(7) var tint_2: texture_2d<f32>;
@group(1) @binding(8) var tint_3: texture_2d<f32>;

@vertex
fn sheet_vertex(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    return vec4f(f32(vertex & 1u) * 4.0 - 1.0, f32(vertex >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

fn grid_at(p: vec2f, step: f32, at: vec2f) -> f32 {
    let off = abs(fract((p - at) / step + 0.5) - 0.5) * step;
    let near = clamp(vec2f(0.5 + 0.5 * g.ratio) - off, vec2f(0.0), vec2f(1.0));
    return select(near.x * near.y, max(near.x, near.y) * 0.5, sheet.counts.y == 1u);
}

// Lays the four layers of one mask picture over what is below them.
fn lay(below: vec4f, cover: vec4f, four: u32, at: vec2i) -> vec4f {
    // Most of the picture has nothing on most layers.
    if all(cover <= vec4f(0.0)) {
        return below;
    }
    let first = four * 4u;
    let a = cover * vec4f(sheet.colours[first].a, sheet.colours[first + 1u].a, sheet.colours[first + 2u].a, sheet.colours[first + 3u].a);
    let hidden = min(a * sheet.hides[four], vec4f(1.0));
    var out = below;
    out = one(out, first, a.x, hidden.x, at);
    out = one(out, first + 1u, a.y, hidden.y, at);
    out = one(out, first + 2u, a.z, hidden.z, at);
    return one(out, first + 3u, a.w, hidden.w, at);
}

fn one(below: vec4f, layer: u32, strength: f32, hidden: f32, at: vec2i) -> vec4f {
    var colour = sheet.colours[layer].rgb * strength;
    if sheet.counts.z > 0u && strength > 0.0 {
        colour += tinted(layer, strength / sheet.colours[layer].a, at);
    }
    return vec4f(colour, hidden) + below * (1.0 - hidden);
}

// What coloured copper changes about the colour of a layer: its own comes in and that of the layer goes. `cover` is how
// much of the pixel has something of the layer.
fn tinted(layer: u32, cover: f32, at: vec2i) -> vec3f {
    var t = vec4f(0.0);
    if layer == sheet.tints.x {
        t = textureLoad(tint_0, at, 0);
    } else if layer == sheet.tints.y {
        t = textureLoad(tint_1, at, 0);
    } else if layer == sheet.tints.z {
        t = textureLoad(tint_2, at, 0);
    } else if layer == sheet.tints.w {
        t = textureLoad(tint_3, at, 0);
    }
    t = tint_of(t, cover);
    let grey = vec3f(dot(t.rgb, vec3f(0.3, 0.59, 0.11)));
    let own = (mix(t.rgb, grey, sheet.kept.y) - sheet.behind.rgb * t.a) * sheet.kept.x;
    return (own - sheet.colours[layer].rgb * t.a) * sheet.colours[layer].a;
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
    out = vec4f(out.rgb - sheet.behind.rgb * out.a, out.a);
    if sheet.counts.x > 0u { out = lay(out, textureLoad(mask_0, at, 0), 0u, at); }
    if sheet.counts.x > 4u { out = lay(out, textureLoad(mask_1, at, 0), 1u, at); }
    if sheet.counts.x > 8u { out = lay(out, textureLoad(mask_2, at, 0), 2u, at); }
    if sheet.counts.x > 12u { out = lay(out, textureLoad(mask_3, at, 0), 3u, at); }
    if out.a <= 0.0 {
        return vec4f(0.0);
    }
    return finish(out.rgb / out.a + sheet.behind.rgb, out.a);
}
