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

