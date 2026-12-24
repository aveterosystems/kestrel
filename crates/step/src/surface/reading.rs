//! Surfaces as the file writes them.

use super::Surface;
use crate::file::{File, Value};
use crate::spline::{Spacing, weighted};

/// How many surfaces may stand for one another. More is a file that loops.
const DEEPEST: usize = 8;

impl File<'_> {
    /// The surface with this number, if it is of a kind known here.
    pub fn surface(&self, id: u32) -> Option<Surface> {
        self.surface_in(id, 0)
    }

    fn surface_in(&self, id: u32, depth: usize) -> Option<Surface> {
        let v = self.any(id);
        let n = |i: usize| v.get(i).and_then(Value::number);
        let to = |i: usize| v.get(i).and_then(Value::id);
        Some(match self.name(id) {
            "PLANE" => Surface::Plane(self.frame(to(1)?)?),
            "CYLINDRICAL_SURFACE" => Surface::Cone(self.frame(to(1)?)?, n(2)?, 0.0),
            "CONICAL_SURFACE" => Surface::Cone(self.frame(to(1)?)?, n(2)?, (n(3)? * self.angle).tan()),
            "SPHERICAL_SURFACE" => Surface::Sphere(self.frame(to(1)?)?, n(2)?),
            "TOROIDAL_SURFACE" | "DEGENERATE_TOROIDAL_SURFACE" => Surface::Torus(self.frame(to(1)?)?, n(2)?, n(3)?),
            "SURFACE_OF_LINEAR_EXTRUSION" => {
                let along = self.get(to(2)?, "VECTOR")?;
                Surface::Extrusion(
                    self.curve(to(1)?)?,
                    self.direction(along.get(1)?.id()?)?.try_normalize()?,
                )
            }
            "SURFACE_OF_REVOLUTION" => Surface::Revolution(self.curve(to(1)?)?, self.frame(to(2)?)?),
            "RECTANGULAR_TRIMMED_SURFACE" | "CURVE_BOUNDED_SURFACE" if depth < DEEPEST => {
                self.surface_in(to(1)?, depth + 1)?
            }
            _ => self.spline_surface(id)?,
        })
    }

    fn spline_surface(&self, id: u32) -> Option<Surface> {
        let (shape, spacing) = if let Some(plain) = self.plain_spline(id, "SURFACE") {
            plain
        } else {
            let whole = self.get(id, "B_SPLINE_SURFACE_WITH_KNOTS")?;
            if whole.len() > 11 {
                (whole[1..4].to_vec(), Spacing::Given(whole[8..12].to_vec()))
            } else {
                (self.get(id, "B_SPLINE_SURFACE")?, Spacing::Given(whole))
            }
        };
        let rows = shape.get(2)?.list();
        let points: Option<Vec<_>> = rows.iter().flat_map(Value::ids).map(|p| self.point(p)).collect();
        let points = points?;
        let across = points.len() / rows.len().max(1);
        let u = spacing.knots(shape.first()?.number(), rows.len(), 0, 2)?;
        let v = spacing.knots(shape.get(1)?.number(), across, 1, 3)?;
        if points.len() != u.count * v.count {
            return None;
        }
        let weights = self.get(id, "RATIONAL_B_SPLINE_SURFACE");
        let weighted = weighted(&points, weights.as_ref().and_then(|w| w.first()))?;
        Some(Surface::Spline(u, v, weighted))
    }
}
