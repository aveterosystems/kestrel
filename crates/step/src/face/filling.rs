//! What is inside the rings of a face, cut into triangles.

use std::collections::HashMap;

use glam::{DVec2, DVec3};
use i_overlay::{
    core::{
        fill_rule::FillRule,
        overlay::{IntOverlayOptions, Overlay},
        overlay_rule::OverlayRule,
    },
    i_float::int::point::IntPoint,
};
use i_triangle::int::unchecked::IntUncheckedTriangulatable;

use super::lattice::lattice;
use super::{Corner, Cut, Triangles};
use crate::surface::Surface;

/// A place in whole steps, as the overlay counts.
pub(super) type Whole = IntPoint<i32>;

/// Whole steps in one unit of a ring's coordinates, once those are scaled to about a triangle's size.
const FINE: f64 = (1 << 18) as f64;
/// Rings end up no larger than this, which leaves room for sums.
const LARGEST: f64 = (1 << 28) as f64;
/// Points inside a curved face, at most.
const INSIDE: usize = 20_000;

/// The places of corners in space, by whole steps.
type Known = HashMap<(i32, i32), DVec3>;

impl Cut<'_> {
    /// Adds the triangles between the rings. `None` when a ring runs off to nowhere.
    pub(super) fn fill(&self, rings: &[Vec<Corner>], out: &mut Triangles) -> Option<()> {
        let flat = matches!(self.surface, Surface::Plane(_));
        let steps = self.steps(rings, flat)?;
        let (known, paths) = steps.snap(rings);
        // Points along a straight side matter too: on the surface that side may be bent.
        let options = IntOverlayOptions {
            preserve_input_collinear: true,
            preserve_output_collinear: true,
            ..Default::default()
        };
        let shapes = Overlay::from_subj_custom(&paths, options, Default::default())
            .overlay(OverlayRule::Subject, FillRule::EvenOdd);
        // Some faces have no width to speak of, and leaving those out is right.
        for shape in &shapes {
            let points = if flat { vec![] } else { lattice(shape, steps.fine) };
            self.triangulate(shape, &points, &steps, &known, out);
        }
        Some(())
    }

    /// How large triangles are, and how fine to count.
    fn steps(&self, rings: &[Vec<Corner>], flat: bool) -> Option<Steps> {
        let all = || rings.iter().flatten().map(|c| c.0);
        let lo = all().fold(DVec2::MAX, DVec2::min);
        let hi = all().fold(DVec2::MIN, DVec2::max);
        if !(lo.is_finite() && hi.is_finite()) {
            return None;
        }
        let mut unit = self.surface.steps(lo, hi, self.tolerance);
        if flat {
            unit = DVec2::splat(((hi - lo).max_element() / 512.0).max(1e-9));
        }
        let mut count = (hi - lo) / unit;
        while !flat && count.x.max(1.0) * count.y.max(1.0) > INSIDE as f64 {
            unit *= 1.25;
            count = (hi - lo) / unit;
        }
        let fine = FINE.min(LARGEST / count.max_element().max(1e-9));
        Some(Steps { lo, unit, fine })
    }

    /// Adds the triangles of one shape, with `points` inside it.
    fn triangulate(
        &self,
        shape: &Vec<Vec<Whole>>,
        points: &[Whole],
        steps: &Steps,
        known: &Known,
        out: &mut Triangles,
    ) {
        let mesh = if points.is_empty() {
            shape.uncheck_triangulate()
        } else {
            shape.uncheck_triangulate_with_steiner_points(points)
        };
        let mesh = mesh.into_delaunay();
        let first = out.points.len() as u32;
        out.points.extend(mesh.points().iter().map(|p| {
            let uv = steps.lo + DVec2::new(p.x as f64, p.y as f64) / steps.fine * steps.unit;
            let corner = known.get(&(p.x, p.y)).copied();
            let at = corner.unwrap_or_else(|| self.surface.at(uv.x, uv.y));
            let normal = self.surface.normal(uv.x, uv.y);
            (at, if self.forward { normal } else { -normal })
        }));
        // The filler always goes one way round, so a face turned inside out has to be turned back.
        for t in mesh.triangle_indices::<u32>().as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| mesh.points()[i as usize]);
            let left = (b.x - a.x) as i64 * (c.y - a.y) as i64 - (b.y - a.y) as i64 * (c.x - a.x) as i64 > 0;
            let t = if left == self.forward { *t } else { [t[0], t[2], t[1]] };
            out.indices.extend(t.map(|i| first + i));
        }
    }
}

/// The way from the surface's coordinates to whole steps.
struct Steps {
    lo: DVec2,
    /// About the size of a triangle.
    unit: DVec2,
    /// Whole steps in one unit.
    fine: f64,
}

impl Steps {
    fn whole(&self, p: DVec2) -> Whole {
        let q = (p - self.lo) / self.unit * self.fine;
        Whole::new(q.x.round() as i32, q.y.round() as i32)
    }

    /// The rings in whole steps, and where each of their corners is in space.
    fn snap(&self, rings: &[Vec<Corner>]) -> (Known, Vec<Vec<Whole>>) {
        let mut known = Known::new();
        let mut paths = vec![];
        for ring in rings {
            let mut path: Vec<Whole> = vec![];
            for corner in ring {
                let p = self.whole(corner.0);
                known.entry((p.x, p.y)).or_insert(corner.1);
                if path.last() != Some(&p) {
                    path.push(p);
                }
            }
            if path.len() > 2 {
                paths.push(path);
            }
        }
        (known, paths)
    }
}
