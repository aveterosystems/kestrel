// Places are in millimetres from the camera's centre, with x and y as on the board and z up.
// Board places are whole nanometres, and the centre is taken away before anything becomes a float.
//
// Flat things are first drawn as plain cover into channels of a picture, each at its own height as the
// camera sees it. The faces of the board then read those channels and decide what every pixel is made of.

struct Globals {
    // These take a place to clip space.
    x: vec4f,
    y: vec4f,
    z: vec4f,
    w: vec4f,
    // The camera's centre in whole nanometres from the scene's origin, and what is left over.
    centre: vec2i,
    part: vec2f,
    // Half the picture in pixels.
    half: vec2f,
    // The height of the camera's centre.
    height: f32,
    ratio: f32,
    // The viewer's place, or with a last number of zero the way towards them.
    eye: vec4f,
    // What lies this way of the cut is gone: x, y, z, and how far off the cut is.
    cut: vec4f,
    // Where the height map starts, and one over how wide it is.
    map: vec4f,
    // One texel of the height map in millimetres, how strong its shade is, how far the light has come, and a net is lit.
    more: vec4f,
    // From places to the grid of distances: offset and scale.
    field: vec4f,
    // Faces of the board: top and bottom, then the bare laminate's.
    faces: vec4f,
    // How far parts on the top and on the bottom are lifted when it is pulled apart.
    lift: vec4f,
    ground: vec4f,
    // Mask and printing, top and bottom, the finish, copper, laminate, lit copper, selected, hovered.
    paints: array<vec4f, 10>,
    // Each slab: top, bottom, kind and which copper it is or lies below.
    slabs: array<vec4f, 80>,
    // How many slabs there are, how many copper layers, how far apart it is pulled from 0 to 1, and whether mask shows.
    counts: vec4f,
    // The colour of each copper layer when pulled apart.
    layers: array<vec4f, 32>,
    // The top and bottom of each copper layer.
    levels: array<vec4f, 32>,
    // Along the cut: where the rows start, and one over how long they are.
    rows: vec4f,
    // How strongly lit nets and results show, from one contour line of those to the next, and the same for the field over the board.
    paint: vec4f,
    // The board as the 2D canvas has it, and the colours of results. These are kept as they are written.
    board: vec4f,
    ramp: array<vec4f, 5>,
}

override CUT: bool = false;

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(0) @binding(2) var field: texture_2d_array<f32>;

const PI = 3.14159265;

fn mm(p: vec2i) -> vec2f {
    return (vec2f(p - g.centre) - g.part) * 1e-6;
}

fn clip(p: vec3f) -> vec4f {
    let q = vec4f(p, 1.0);
    return vec4f(dot(g.x, q), dot(g.y, q), dot(g.z, q), dot(g.w, q));
}

fn gone(p: vec3f) -> bool {
    return CUT && dot(g.cut.xyz, p) > g.cut.w;
}

// Where the line of sight through a pixel meets a height, and how far that moves for each pixel.
struct Spot {
    at: vec2f,
    shift: mat2x2f,
}

fn spot(ndc: vec2f, z: f32) -> Spot {
    let a = g.x - g.w * ndc.x;
    let b = g.y - g.w * ndc.y;
    let r = -vec2f(a.z * z + a.w, b.z * z + b.w);
    var det = a.x * b.y - a.y * b.x;
    det = select(det, 1e-20, abs(det) < 1e-20);
    // The inverse of the two rows, column by column.
    let i = mat2x2f(vec2f(b.y, -b.x), vec2f(-a.y, a.x)) * (1.0 / det);
    let at = i * r;
    let w = dot(g.w, vec4f(at, z, 1.0));
    // Made in one piece, since on Direct3D naga 31 loses a matrix of two rows that is written into a structure.
    return Spot(at, mat2x2f(i[0] * (w / g.half.x), i[1] * (w / g.half.y)));
}

fn moves(p: vec2f, z: f32) -> mat2x2f {
    let c = clip(vec3f(p, z));
    return spot(c.xy / max(c.w, 1e-4), z).shift * (1.0 + slot.coarse);
}

// How much of the board a pixel covers, the long way and the short way.
fn foot(m: mat2x2f) -> vec2f {
    let a = dot(m[0], m[0]) + dot(m[1], m[1]);
    let d = abs(determinant(m));
    let long = sqrt(max((a + sqrt(max(a * a - 4.0 * d * d, 0.0))) * 0.5, 1e-20));
    let short = d / long;
    // Nearly level with the viewer it would have no end.
    return vec2f(min(long, 16.0 * short), short);
}

