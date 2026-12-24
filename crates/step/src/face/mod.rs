//! One face as triangles: its edges as rings in the surface's own coordinates, then filled.
//!
//! - `edges` turns the edges into points. They come from the edge alone, so both faces that share it
//!   have the same ones and no gap opens.
//! - `unrolling` follows a ring of them over the surface.
//! - `closing` joins rings that go right round it.
//! - `filling` cuts what is inside the rings into triangles, with points of a `lattice` between.

mod closing;
mod edges;
mod filling;
mod lattice;
mod unrolling;

use glam::{DVec2, DVec3};

use crate::file::File;
use crate::surface::Surface;

pub use edges::Edges;

/// The triangles of a face.
#[derive(Default)]
pub struct Triangles {
    /// Places, each with the way straight up from the surface.
    pub points: Vec<(DVec3, DVec3)>,
    pub indices: Vec<u32>,
}

/// Adds the triangles of a face. `None` when it cannot be made sense of.
pub fn face(file: &File, id: u32, edges: &mut Edges, tolerance: f64, out: &mut Triangles) -> Option<()> {
    let v = file.any(id);
    let surface = file.surface(v.get(2)?.id()?)?;
    let cut = Cut {
        period: surface.period(),
        surface: &surface,
        forward: v.get(3)?.is_true(),
        tolerance,
    };
    let bounds = v.get(1)?.ids();
    let rings: Option<Vec<_>> = bounds.map(|b| edges::ring(file, b, edges, tolerance)).collect();
    let mut rings = rings?;
    // A lone point says that the face has no edge at all, as on a whole ball.
    rings.retain(|r| r.len() > 1);
    let rings: Vec<Vec<Corner>> = if rings.is_empty() {
        vec![cut.bare()?]
    } else {
        let loops: Option<Vec<_>> = rings.iter().map(|r| cut.unroll(r)).collect();
        cut.close(loops?)
    };
    if let (Surface::Plane(frame), [ring]) = (&surface, &rings[..])
        && (3..=4).contains(&ring.len())
        && convex(ring)
    {
        cut.fan(ring, frame.z, out);
        return Some(());
    }
    cut.fill(&rings, out)
}

/// How one face is to be cut.
struct Cut<'a> {
    surface: &'a Surface,
    /// After how much each coordinate is back at the same place. Zero is never.
    period: [f64; 2],
    /// Whether the outside of the face is that of the surface.
    forward: bool,
    tolerance: f64,
}

impl Cut<'_> {
    /// Which way round the filled side makes a ring go.
    fn sign(&self) -> f64 {
        if self.forward { 1.0 } else { -1.0 }
    }

    /// A flat face with nothing but corners needs no filling.
    fn fan(&self, ring: &[Corner], up: DVec3, out: &mut Triangles) {
        let normal = if self.forward { up } else { -up };
        let first = out.points.len() as u32;
        out.points.extend(ring.iter().map(|c| (c.1, normal)));
        let right_way = area(ring) * self.sign() > 0.0;
        for i in 1..ring.len() as u32 - 1 {
            let two = if right_way { [i, i + 1] } else { [i + 1, i] };
            out.indices.extend([first, first + two[0], first + two[1]]);
        }
    }
}

/// A corner of a ring in the surface's coordinates and in space.
type Corner = (DVec2, DVec3);

/// Above zero when the ring goes anticlockwise.
fn area(ring: &[Corner]) -> f64 {
    let next = ring.iter().cycle().skip(1);
    ring.iter().zip(next).map(|(a, b)| a.0.perp_dot(b.0)).sum::<f64>() / 2.0
}

fn convex(ring: &[Corner]) -> bool {
    let n = ring.len();
    let turn = |i: usize| {
        let (a, b, c) = (ring[i].0, ring[(i + 1) % n].0, ring[(i + 2) % n].0);
        (b - a).perp_dot(c - b)
    };
    (0..n).all(|i| turn(i) > 0.0) || (0..n).all(|i| turn(i) < 0.0)
}
