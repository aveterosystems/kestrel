//! Points, directions and the frames that places are measured in.

use glam::{DAffine3, DMat3, DVec2, DVec3};

use crate::file::{File, Value};

/// A place and three directions at right angles.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub at: DVec3,
    pub x: DVec3,
    pub y: DVec3,
    pub z: DVec3,
}

impl Frame {
    /// `x` is put at right angles to `z`. Without one, any will do.
    pub fn new(at: DVec3, z: DVec3, x: Option<DVec3>) -> Self {
        let z = z.try_normalize().unwrap_or(DVec3::Z);
        let flat = |v: DVec3| (v - z * v.dot(z)).try_normalize();
        let x = x.and_then(flat).unwrap_or_else(|| z.any_orthonormal_vector());
        Self {
            at,
            x,
            y: z.cross(x),
            z,
        }
    }

    /// A point as the frame sees it.
    pub fn local(&self, p: DVec3) -> DVec3 {
        let d = p - self.at;
        DVec3::new(d.dot(self.x), d.dot(self.y), d.dot(self.z))
    }

    /// Where a point the frame sees so is.
    pub fn out(&self, x: f64, y: f64, z: f64) -> DVec3 {
        self.at + self.x * x + self.y * y + self.z * z
    }

    /// From what the frame sees to where it is.
    pub fn matrix(&self) -> DAffine3 {
        DAffine3::from_mat3_translation(DMat3::from_cols(self.x, self.y, self.z), self.at)
    }
}

/// The angle of a place in a plane, or `None` in the very middle.
pub fn angle(p: DVec2) -> Option<f64> {
    (p.length() > 1e-7).then(|| p.y.atan2(p.x))
}

impl File<'_> {
    /// Three numbers. A flat one has two.
    fn three(&self, id: u32, name: &str) -> Option<DVec3> {
        let v = self.get(id, name)?;
        let v = v.iter().find(|v| !v.list().is_empty())?.list();
        let n = |i: usize| v.get(i).and_then(Value::number);
        Some(DVec3::new(n(0)?, n(1)?, n(2).unwrap_or(0.0)))
    }

    pub fn point(&self, id: u32) -> Option<DVec3> {
        self.three(id, "CARTESIAN_POINT")
    }

    pub fn direction(&self, id: u32) -> Option<DVec3> {
        self.three(id, "DIRECTION")
    }

    pub fn frame(&self, id: u32) -> Option<Frame> {
        let v = self.any(id);
        let dir = |i: usize| v.get(i).and_then(Value::id).and_then(|d| self.direction(d));
        Some(Frame::new(
            self.point(v.get(1)?.id()?)?,
            dir(2).unwrap_or(DVec3::Z),
            dir(3),
        ))
    }
}
