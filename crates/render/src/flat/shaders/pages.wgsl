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
    var out: Shape;
    if (prim.bits & LETTER) != 0u {
        out = cover_letter(vertex, prim, ink.line);
    } else {
        let kind = (prim.bits >> 2u) & 7u;
        out = cover(vertex, prim, ink.grow * g.ratio, 1.0, g.classes[kind / 4u][kind % 4u]);
    }
    let ends = unpack2x16unorm(prim.mask);
    out.far = vec2f(mix(ends.x, ends.y, out.far.x), mix(ends.x, ends.y, out.far.y));
    out.paint = page_colour(ink.colour);
    return out;
}

@fragment
fn page_fragment(s: Shape) -> @location(0) vec4f {
    if (s.bits & LETTER) != 0u {
        return finish(s.paint.rgb, letter_covers(s) * s.more.w * reached(s.far.x) * s.paint.a);
    }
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
