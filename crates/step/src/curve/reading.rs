//! Curves as the file writes them.

use crate::curve::Curve;
use crate::file::{File, Value};
use crate::spline::{Knots, Spacing, weighted};

/// How many curves may stand for one another. More is a file that loops.
const DEEPEST: usize = 8;

impl File<'_> {
    /// The curve with this number, if it is of a kind known here.
    pub fn curve(&self, id: u32) -> Option<Curve> {
        self.curve_in(id, 0)
    }

    fn curve_in(&self, id: u32, depth: usize) -> Option<Curve> {
        let v = self.any(id);
        let n = |i: usize| v.get(i).and_then(Value::number);
        let to = |i: usize| v.get(i).and_then(Value::id);
        Some(match self.name(id) {
            "LINE" => {
                let vector = self.get(to(2)?, "VECTOR")?;
                Curve::Line(
                    self.point(to(1)?)?,
                    self.direction(vector.get(1)?.id()?)?.try_normalize()?,
                )
            }
            "CIRCLE" => Curve::Ellipse(self.frame(to(1)?)?, n(2)?, n(2)?),
            "ELLIPSE" => Curve::Ellipse(self.frame(to(1)?)?, n(2)?, n(3)?),
            "SURFACE_CURVE" | "SEAM_CURVE" | "INTERSECTION_CURVE" | "TRIMMED_CURVE" if depth < DEEPEST => {
                self.curve_in(to(1)?, depth + 1)?
            }
            "POLYLINE" => self.polyline(v.get(1)?)?,
            _ => self.spline_curve(id)?,
        })
    }

    /// Straight lines from point to point are a spline of the first degree.
    fn polyline(&self, points: &Value) -> Option<Curve> {
        let points: Option<Vec<_>> = points.ids().map(|p| self.point(p)).collect();
        let points = points.filter(|p| p.len() > 1)?;
        let count = points.len();
        let ends = [0].into_iter().chain(0..count).chain([count - 1]);
        let knots = Knots {
            degree: 1,
            at: ends.map(|i| i as f64).collect(),
            count,
        };
        Some(Curve::Spline(knots, weighted(&points, None)?))
    }

    fn spline_curve(&self, id: u32) -> Option<Curve> {
        // Written as one record, or as several with the name left to the first of them.
        let (shape, spacing) = if let Some(plain) = self.plain_spline(id, "CURVE") {
            plain
        } else {
            let v = self.get(id, "B_SPLINE_CURVE_WITH_KNOTS")?;
            if v.len() > 7 {
                (v[1..3].to_vec(), Spacing::Given(v[6..8].to_vec()))
            } else {
                (self.get(id, "B_SPLINE_CURVE")?, Spacing::Given(v))
            }
        };
        let points: Option<Vec<_>> = shape.get(1)?.ids().map(|p| self.point(p)).collect();
        let points = points?;
        let knots = spacing.knots(shape.first()?.number(), points.len(), 0, 1)?;
        let weights = self.get(id, "RATIONAL_B_SPLINE_CURVE");
        let weighted = weighted(&points, weights.as_ref().and_then(|w| w.first()))?;
        Some(Curve::Spline(knots, weighted))
    }
}
