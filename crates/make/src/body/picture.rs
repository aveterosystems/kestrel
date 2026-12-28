//! What a body looks like from the front, the side, the top and at an angle, in one picture, drawn without the graphics
//! card so that it is the same on every computer.

use ecad_model::Footprint;
use glam::DVec3;

use super::feet::feet;
use super::{Built, Material};

/// How wide and high the picture of one side is.
const WIDE: usize = 520;
const HIGH: usize = 400;
/// Room left around the body.
const EDGE: f64 = 24.0;
/// Dots drawn for each of the picture, along both sides, so that edges are smooth.
const FINE: usize = 2;
/// How thick the pads are drawn.
const PAD: f64 = 0.06;

/// Four sides of a body: the front and the right side above, the top and a view at an angle below.
#[derive(Clone, Debug)]
pub struct Picture {
    pub png: Vec<u8>,
    /// How many millimetres the width of each of the four is, to the same scale for all.
    pub width: f64,
}

/// Where it is seen from, by what points right, up and to whoever looks.
struct Side {
    right: DVec3,
    up: DVec3,
    near: DVec3,
}

impl Side {
    fn new(right: DVec3, up: DVec3) -> Self {
        Self {
            right,
            up,
            near: right.cross(up),
        }
    }

    fn seen(&self, p: DVec3) -> DVec3 {
        DVec3::new(self.right.dot(p), self.up.dot(p), self.near.dot(p))
    }
}

struct Face {
    at: [DVec3; 3],
    normal: [DVec3; 3],
    colour: [f64; 3],
}

/// Draws a body on the pads of its footprint. The front is the side that is at the bottom of the footprint.
pub fn picture(built: &Built, footprint: &Footprint) -> Result<Picture, String> {
    let mut faces = pads(footprint);
    for piece in &built.pieces {
        let [red, green, blue, _] = piece.material.colour().map(f64::from);
        for by in &piece.copies {
            faces.extend(piece.triangles.iter().map(|t| Face {
                at: t.at.map(|p| p + by),
                normal: t.normal,
                colour: [red, green, blue],
            }));
        }
    }
    let (sin, cos) = 35f64.to_radians().sin_cos();
    let right = DVec3::new(cos, sin, 0.0);
    let away = DVec3::new(-sin, cos, 0.0);
    let sides = [
        Side::new(DVec3::X, DVec3::Z),
        Side::new(DVec3::Y, DVec3::Z),
        Side::new(DVec3::X, DVec3::Y),
        Side::new(right, away * sin + DVec3::Z * cos),
    ];
    let rooms = sides.each_ref().map(|side| room(&faces, side));
    let scale = rooms.iter().fold(f64::INFINITY, |least, [low, high]| {
        let size = *high - *low;
        let fits = |size: f64, dots: usize| (dots as f64 - 2.0 * EDGE) / size.max(1e-3);
        least.min(fits(size.x, WIDE)).min(fits(size.y, HIGH))
    });
    let mut dots = vec![255u8; WIDE * 2 * HIGH * 2 * 3];
    for (i, (side, room)) in sides.iter().zip(&rooms).enumerate() {
        let one = drawn(&faces, side, (room[0] + room[1]) / 2.0, scale);
        for (y, line) in one.as_chunks::<{ WIDE * 3 }>().0.iter().enumerate() {
            let at = ((i / 2 * HIGH + y) * WIDE * 2 + i % 2 * WIDE) * 3;
            dots[at..at + WIDE * 3].copy_from_slice(line);
        }
    }
    Ok(Picture {
        png: written(&dots).map_err(|e| format!("Couldn't draw the picture: {e}"))?,
        width: WIDE as f64 / scale,
    })
}

fn room(faces: &[Face], side: &Side) -> [DVec3; 2] {
    let corners = faces.iter().flat_map(|face| face.at).map(|p| side.seen(p));
    corners.fold([DVec3::INFINITY, DVec3::NEG_INFINITY], |[low, high], p| {
        [low.min(p), high.max(p)]
    })
}

/// The copper of the pads as thin plates under the top of the board.
fn pads(footprint: &Footprint) -> Vec<Face> {
    let [red, green, blue, _] = Material::Copper.colour().map(f64::from);
    let mut all = vec![];
    for foot in feet(footprint) {
        let (x, y, [a, b]) = (foot.at[0], -foot.at[1], foot.half);
        let low = DVec3::new(x - a, y - b, -PAD);
        let high = DVec3::new(x + a, y + b, 0.0);
        for axis in 0..3 {
            let (u, v) = (DVec3::AXES[(axis + 1) % 3], DVec3::AXES[(axis + 2) % 3]);
            let size = high - low;
            for (from, u, v) in [(low, v, u), (high, -u, -v)] {
                let (u, v) = (u * size, v * size);
                let normal = [u.cross(v).normalize_or(DVec3::Z); 3];
                let colour = [red, green, blue];
                all.push(Face {
                    at: [from, from + u, from + u + v],
                    normal,
                    colour,
                });
                all.push(Face {
                    at: [from, from + u + v, from + v],
                    normal,
                    colour,
                });
            }
        }
    }
    all
}

/// The nearest thing at a dot.
#[derive(Clone, Copy)]
struct Dot {
    far: f64,
    normal: DVec3,
    colour: [f64; 3],
}

/// One view, three bytes for each dot.
fn drawn(faces: &[Face], side: &Side, middle: DVec3, scale: f64) -> Vec<u8> {
    let (wide, high) = (WIDE * FINE, HIGH * FINE);
    let empty = Dot {
        far: f64::NEG_INFINITY,
        normal: DVec3::ZERO,
        colour: [1.0; 3],
    };
    let mut dots = vec![empty; wide * high];
    let fine = scale * FINE as f64;
    for face in faces {
        let normal = face.normal.map(|n| side.seen(n));
        let at = face.at.map(|p| {
            let p = side.seen(p) - middle;
            DVec3::new(p.x * fine + wide as f64 / 2.0, high as f64 / 2.0 - p.y * fine, p.z)
        });
        fill(&mut dots, wide, at, normal, face.colour);
    }
    let mut out = Vec::with_capacity(WIDE * HIGH * 3);
    for y in 0..HIGH {
        for x in 0..WIDE {
            let mut sum = [0.0; 3];
            for k in 0..FINE * FINE {
                let lit = lit(&dots, wide, (y * FINE + k / FINE) * wide + x * FINE + k % FINE, scale);
                (0..3).for_each(|i| sum[i] += lit[i]);
            }
            out.extend(sum.map(|v| (v / (FINE * FINE) as f64 * 255.0).round().clamp(0.0, 255.0) as u8));
        }
    }
    out
}

/// Fills one triangle where it is nearer than what is there.
fn fill(dots: &mut [Dot], wide: usize, at: [DVec3; 3], normal: [DVec3; 3], colour: [f64; 3]) {
    let [a, b, c] = at;
    let side = |p: DVec3, q: DVec3, x: f64, y: f64| (q.x - p.x) * (y - p.y) - (q.y - p.y) * (x - p.x);
    let whole = side(a, b, c.x, c.y);
    if whole.abs() < 1e-9 {
        return;
    }
    let (low, high) = (a.min(b).min(c), a.max(b).max(c));
    let tall = dots.len() / wide;
    let range =
        |low: f64, high: f64, most: usize| low.floor().max(0.0) as usize..(high.ceil().max(0.0) as usize).min(most);
    for y in range(low.y, high.y, tall) {
        for x in range(low.x, high.x, wide) {
            let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
            let parts = [side(b, c, px, py), side(c, a, px, py), side(a, b, px, py)].map(|part| part / whole);
            if parts.iter().any(|part| *part < 0.0) {
                continue;
            }
            let far = a.z * parts[0] + b.z * parts[1] + c.z * parts[2];
            let dot = &mut dots[y * wide + x];
            if far > dot.far {
                let normal = normal[0] * parts[0] + normal[1] * parts[1] + normal[2] * parts[2];
                *dot = Dot {
                    far,
                    normal: normal.normalize_or(DVec3::Z),
                    colour,
                };
            }
        }
    }
}

/// The colour of a dot in the light, with a line where the surface breaks off or bends sharply.
fn lit(dots: &[Dot], wide: usize, i: usize, scale: f64) -> [f64; 3] {
    let dot = dots[i];
    let next = [i + 1, i + wide].map(|k| dots.get(k).copied().unwrap_or(dot));
    let is_edge = next.iter().any(|other| {
        let step = (dot.far - other.far).abs();
        let steep = 6.0 / scale / dot.normal.z.abs().max(0.05);
        dot.far.is_finite() != other.far.is_finite()
            || (dot.far.is_finite() && (step > steep || dot.normal.dot(other.normal) < 0.8))
    });
    if is_edge {
        // Light on dark things, where a dark line can't be seen.
        let is_dark = dot.far.is_finite() && dot.colour.iter().sum::<f64>() < 0.9;
        return if is_dark { [0.62; 3] } else { [0.12; 3] };
    }
    if !dot.far.is_finite() {
        return dot.colour;
    }
    let light = dot.normal.dot(DVec3::new(-0.35, 0.55, 0.76)).max(0.0);
    dot.colour.map(|c| (c * (0.55 + 0.5 * light) + 0.1).min(1.0))
}

fn written(dots: &[u8]) -> Result<Vec<u8>, png::EncodingError> {
    let mut out = vec![];
    let mut png = png::Encoder::new(&mut out, WIDE as u32 * 2, HIGH as u32 * 2);
    png.set_color(png::ColorType::Rgb);
    png.set_depth(png::BitDepth::Eight);
    let mut writer = png.write_header()?;
    writer.write_image_data(dots)?;
    writer.finish()?;
    Ok(out)
}
