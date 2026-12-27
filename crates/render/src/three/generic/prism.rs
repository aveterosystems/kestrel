//! Upright solids over an outline of any shape, for parts whose footprint draws more than a rectangle.

use i_overlay::i_float::int::point::IntPoint;
use i_triangle::int::unchecked::IntUncheckedTriangulatable;

use super::solid::{Solid, band, cap_point};

/// Corners are kept to a thousandth of a millimetre while an end is cut into triangles.
const FINE: f64 = 1000.0;

impl Solid {
    /// A solid over a closed outline that does not cross itself, whichever way round it goes.
    pub fn prism(&mut self, colour: ecad_step::Colour, outline: &[[f64; 2]], z: [f64; 2]) {
        let mut ring = outline.to_vec();
        if turned(&ring) < 0.0 {
            ring.reverse();
        }
        let whole = |v: f64| (v * FINE).round() as i32;
        let shape = vec![
            ring.iter()
                .map(|p| IntPoint::new(whole(p[0]), whole(p[1])))
                .collect::<Vec<_>>(),
        ];
        let mesh = shape.uncheck_triangulate();
        let points: Vec<[f64; 2]> = mesh
            .points()
            .iter()
            .map(|p| [p.x, p.y].map(|v| f64::from(v) / FINE))
            .collect();
        let corners = mesh.triangle_indices::<u32>();
        let piece = self.piece(colour);
        band(piece, &(z[0], ring.clone()), &(z[1], ring), false);
        for (height, way) in [(z[0], -1.0), (z[1], 1.0)] {
            let first = piece.vertices.len() as u32;
            piece.vertices.extend(points.iter().map(|p| cap_point(*p, height, way)));
            for corner in corners.as_chunks::<3>().0 {
                let at = corner.map(|i| points[i as usize]);
                let [a, b, c] = corner.map(|i| first + i);
                // Seen from the side it faces, a triangle goes round anticlockwise.
                piece
                    .indices
                    .extend(if turned(&at) * way > 0.0 { [a, b, c] } else { [a, c, b] });
            }
        }
    }
}

/// Twice the area inside a ring, below zero where it goes round clockwise.
pub(super) fn turned(ring: &[[f64; 2]]) -> f64 {
    let next = ring.iter().cycle().skip(1);
    ring.iter().zip(next).map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum()
}

#[test]
fn a_prism_is_closed_and_as_large_as_its_outline() {
    // An L of 3 squares, both ways round.
    let mut outline = vec![[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [1.0, 1.0], [1.0, 2.0], [0.0, 2.0]];
    for _ in 0..2 {
        let mut solid = Solid::default();
        solid.prism(super::solid::colour::BODY, &outline, [1.0, 5.0]);
        let volume = |t: [[f32; 3]; 3]| {
            let [a, b, c] = t.map(|p| glam::Vec3::from(p).as_dvec3());
            a.dot(b.cross(c)) / 6.0
        };
        let volume: f64 = solid.triangles().map(|(_, t)| volume(t)).sum();
        assert!((volume - 12.0).abs() < 1e-4, "{volume}");
        outline.reverse();
    }
}
