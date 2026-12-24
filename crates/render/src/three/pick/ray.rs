//! The line of sight, and where it meets things.

use glam::{DAffine3, DVec3};

use crate::three::shape::Shape;

/// In millimetres from the scene's origin.
pub(super) struct Ray {
    pub from: DVec3,
    pub way: DVec3,
}

impl Ray {
    /// The place this far along it.
    pub fn at(&self, t: f64) -> DVec3 {
        self.from + self.way * t
    }

    /// How far it is to where one coordinate has a value.
    pub fn to(&self, axis: usize, value: f64) -> Option<f64> {
        let t = (value - self.from[axis]) / self.way[axis];
        (self.way[axis].abs() > 1e-12 && t > 0.0).then_some(t)
    }

    /// Whether it goes through a box.
    fn through(&self, min: DVec3, max: DVec3) -> bool {
        let (a, b) = ((min - self.from) / self.way, (max - self.from) / self.way);
        // Along a side it is not a number, and `min` and `max` pass over that.
        let (near, far) = (a.min(b).max_element(), a.max(b).min_element());
        near <= far && far > 0.0
    }

    /// How far it is to a triangle.
    fn triangle(&self, p: [DVec3; 3]) -> Option<f64> {
        let (e, f) = (p[1] - p[0], p[2] - p[0]);
        let h = self.way.cross(f);
        let det = e.dot(h);
        if det.abs() < 1e-15 {
            return None;
        }
        let s = self.from - p[0];
        let q = s.cross(e);
        let (u, v) = (s.dot(h) / det, self.way.dot(q) / det);
        let far = f.dot(q) / det;
        (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && far > 0.0).then_some(far)
    }

    /// How far it is to a shape that stands somewhere, of which only places that are `kept` count.
    pub fn shape(&self, shape: &Shape, to: &DAffine3, kept: impl Fn(DVec3) -> bool) -> Option<f64> {
        let back = to.inverse();
        if !back.is_finite() {
            return None;
        }
        // Not made one long, so that distances stay those of the ray outside.
        let own = Ray {
            from: back.transform_point3(self.from),
            way: back.transform_vector3(self.way),
        };
        let grown = DVec3::splat(1e-3);
        let [min, max] = [shape.min, shape.max].map(|v| DVec3::from(v.map(f64::from)));
        if !own.through(min - grown, max + grown) {
            return None;
        }
        // A level that strays 20 um is as good as the finest for a pointer.
        let runs = shape.levels[1].iter();
        let triangles = runs.flat_map(|r| shape.indices[r.start as usize..r.end as usize].as_chunks::<3>().0);
        let corner = |i: u32| DVec3::from(shape.place(&shape.corners[i as usize]).map(f64::from));
        let hits = triangles.filter_map(|t| own.triangle(t.map(corner)));
        hits.filter(|&t| kept(self.at(t))).reduce(f64::min)
    }
}
