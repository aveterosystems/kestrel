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
