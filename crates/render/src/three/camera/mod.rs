//! Looks at the board from anywhere. Straight down it puts every place on the same pixel as the 2D camera.
//!
//! Space is in nanometres: x and y as on the board, so y points down, and z up from the middle of the board.

#[cfg(test)]
mod tests;
mod volume;

use std::f64::consts::PI;

use glam::{DMat3, DQuat, DVec3};

use crate::{camera, three::view::Axis};
pub use volume::Volume;

/// Ways to look that people have names for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Top,
    Bottom,
    Front,
    Back,
    Left,
    Right,
    /// From above and in front, a little to the left.
    Corner,
}

/// Where the board is seen from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// The place in the middle of the picture.
    pub centre: [f64; 3],
    /// Pixels for each nanometre at that place.
    pub scale: f64,
    /// The angle the picture takes in from top to bottom, in radians. Zero is a flat picture without perspective.
    pub lens: f64,
    /// Turns right, up and towards the viewer into space.
    turn: DQuat,
}

/// One pixel is 25 nm at the closest and 2 mm at the furthest.
const ZOOM: (f64, f64) = (5e-7, 0.04);
/// What a lens takes in when nothing else is asked for: 28 degrees, as in the mockup.
pub const LENS: f64 = 28.0 * PI / 180.0;

/// Right, up and towards the viewer. y points down, so these are left-handed, and `turn` holds them with y flipped.
fn basis(turn: DQuat) -> [DVec3; 3] {
    let m = DMat3::from_quat(turn);
    [m.x_axis, m.y_axis, m.z_axis].map(|v| DVec3::new(v.x, -v.y, v.z))
}

fn looking(azimuth: f64, tilt: f64) -> DQuat {
    DQuat::from_rotation_z(azimuth) * DQuat::from_rotation_x(tilt)
}

impl Face {
    /// Azimuth and tilt.
    pub fn angles(self) -> [f64; 2] {
        match self {
            Self::Top => [0.0, 0.0],
            Self::Bottom => [PI, PI],
            Self::Front => [0.0, PI / 2.0],
            Self::Back => [PI, PI / 2.0],
            Self::Left => [-PI / 2.0, PI / 2.0],
            Self::Right => [PI / 2.0, PI / 2.0],
            Self::Corner => [-0.42, 0.85],
        }
    }
}

impl Camera {
    /// Straight down on the surface at height `z`, or up at it when the 2D camera is flipped.
    pub fn over(flat: &camera::Camera, z: f64, lens: f64) -> Self {
        let [azimuth, tilt] = if flat.flipped { Face::Bottom } else { Face::Top }.angles();
        Self {
            centre: [flat.centre[0], flat.centre[1], z],
            scale: flat.scale,
            lens,
            turn: looking(azimuth, tilt),
        }
    }

    /// The 2D camera that shows the surface at height `z` the same way, once this one looks straight at it.
    pub fn flat(&self, z: f64) -> camera::Camera {
        let [_, _, b] = basis(self.turn);
        // Along the line of sight to the surface, where there is one.
        let along = if b.z.abs() > 1e-6 {
            (z - self.centre[2]) / b.z
        } else {
            0.0
        };
        camera::Camera {
            centre: [self.centre[0] + b.x * along, self.centre[1] + b.y * along],
            scale: self.scale,
            flipped: b.z < 0.0,
        }
    }

    /// Shows all of `volume` from one side with a margin of pixels around it.
    pub fn fit(volume: &Volume, face: Face, size: [u32; 2], margin: f64, lens: f64) -> Self {
        let [azimuth, tilt] = face.angles();
        let mut camera = Self {
            centre: [0.0; 3],
            scale: 1e-5,
            lens,
            turn: looking(azimuth, tilt),
        };
        camera.show(volume, size, margin);
        camera
    }

    /// Moves so that all of `volume` is in the picture, without turning.
    pub fn show(&mut self, volume: &Volume, size: [u32; 2], margin: f64) {
        if volume.is_empty() {
            return;
        }
        self.centre = [0, 1, 2].map(|i| (volume.min[i] + volume.max[i]) / 2.0);
        let room = [0, 1].map(|i| (size[i] as f64 / 2.0 - margin).max(1.0));
        self.scale = 1e-5;
        // Perspective changes with the distance, so it takes a few goes, each going most of the way.
        for _ in 0..60 {
            let half = [size[0] as f64 / 2.0, size[1] as f64 / 2.0];
            let mut box2 = [[f64::MAX; 2], [f64::MIN; 2]];
            for c in volume.corners() {
                let (p, w) = self.project(c, size);
                let p = if w > 0.1 {
                    p
                } else {
                    [0, 1].map(|i| (p[i] - half[i]) * 10.0 + half[i])
                };
                box2[0] = [0, 1].map(|i| box2[0][i].min(p[i]));
                box2[1] = [0, 1].map(|i| box2[1][i].max(p[i]));
            }
            let wide = [0, 1].map(|i| ((box2[1][i] - box2[0][i]) / 2.0).max(1e-9));
            let off = [0, 1].map(|i| half[i] - (box2[0][i] + box2[1][i]) / 2.0);
            self.pan(off, self.centre, size);
            let by = (room[0] / wide[0]).min(room[1] / wide[1]).powf(0.6);
            self.scale = (self.scale * by).clamp(ZOOM.0, ZOOM.1);
        }
    }

    /// Right, up and towards the viewer, each one long.
    pub fn axes(&self) -> [[f64; 3]; 3] {
        basis(self.turn).map(|v| v.to_array())
    }

    /// How far round the board the viewer stands, and how far from straight above, in radians.
    pub fn angles(&self) -> [f64; 2] {
        let [r, _, b] = basis(self.turn);
        [(-r.y).atan2(r.x), b.z.clamp(-1.0, 1.0).acos()]
    }

    /// Which way along an axis of the board goes towards the viewer, as a sign.
    pub fn nearer(&self, axis: Axis) -> f64 {
        let [_, up, to] = self.axes();
        // The viewer's way round the board, which is there even straight above it.
        let round = [0, 1].map(|i| to[i] * up[2] - up[i] * to[2]);
        if round[(axis == Axis::Y) as usize] < -1e-6 {
            -1.0
        } else {
            1.0
        }
    }

    /// How much nearer a nanometre towards the viewer is, as a share of the whole distance.
    pub(crate) fn pull(&self, size: [u32; 2]) -> f64 {
        2.0 * self.scale * (self.lens / 2.0).tan() / size[1] as f64
    }

    /// The pixel, and how far away it is with one for the middle of the picture. Nothing at or below zero can be seen.
    fn project(&self, p: [f64; 3], size: [u32; 2]) -> ([f64; 2], f64) {
        let [r, u, b] = basis(self.turn);
        let d = DVec3::from(p) - DVec3::from(self.centre);
        let w = 1.0 - d.dot(b) * self.pull(size);
        let s = self.scale / if w.abs() < 1e-9 { 1e-9 } else { w };
        (
            [size[0] as f64 / 2.0 + d.dot(r) * s, size[1] as f64 / 2.0 - d.dot(u) * s],
            w,
        )
    }

    /// Pixels for each nanometre at a place.
    pub fn scale_at(&self, p: [f64; 3], size: [u32; 2]) -> f64 {
        self.scale / self.project(p, size).1.max(1e-3)
    }

    /// `None` for what is behind the viewer.
    pub fn to_pixel(&self, p: [f64; 3], size: [u32; 2]) -> Option<[f64; 2]> {
        let (at, w) = self.project(p, size);
        (w > 1e-6).then_some(at)
    }

    /// Where the line of sight through a pixel starts, and which way it goes. The start is in front of everything.
    pub fn ray(&self, pixel: [f64; 2], size: [u32; 2]) -> ([f64; 3], [f64; 3]) {
        let [r, u, b] = basis(self.turn);
        let x = (pixel[0] - size[0] as f64 / 2.0) / self.scale;
        let y = (size[1] as f64 / 2.0 - pixel[1]) / self.scale;
        let through = DVec3::from(self.centre) + r * x + u * y;
        let pull = self.pull(size);
        if pull < 1e-15 {
            return ((through + b * 2e9).into(), (-b).into());
        }
        let eye = DVec3::from(self.centre) + b / pull;
        (eye.into(), (through - eye).normalize().into())
    }

    /// Where the line of sight through a pixel meets the height `z`.
    pub fn on(&self, pixel: [f64; 2], size: [u32; 2], z: f64) -> Option<[f64; 3]> {
        let (from, way) = self.ray(pixel, size);
        let t = (z - from[2]) / way[2];
        (way[2].abs() > 1e-9 && t > 0.0).then(|| [from[0] + way[0] * t, from[1] + way[1] * t, z])
    }

    /// Zooms by `factor` and keeps `anchor`, a place in space, on its pixel.
    pub fn zoom(&mut self, anchor: [f64; 3], factor: f64) {
        let to = (self.scale * factor).clamp(ZOOM.0, ZOOM.1);
        let by = self.scale / to;
        self.scale = to;
        self.centre = [0, 1, 2].map(|i| anchor[i] + (self.centre[i] - anchor[i]) * by);
    }

    /// Moves the picture by pixels, exactly so for what is as far away as `anchor`.
    pub fn pan(&mut self, pixels: [f64; 2], anchor: [f64; 3], size: [u32; 2]) {
        let [r, u, _] = basis(self.turn);
        let by = self.project(anchor, size).1.max(1e-3) / self.scale;
        self.centre = (DVec3::from(self.centre) - r * (pixels[0] * by) + u * (pixels[1] * by)).into();
    }

    /// Turns about `pivot`, which stays on its pixel. The angles are in radians: round the board, then over it.
    pub fn orbit(&mut self, round: f64, over: f64, pivot: [f64; 3]) {
        let [azimuth, tilt] = self.angles();
        self.look(azimuth + round, (tilt + over).clamp(0.0, PI), pivot);
    }

    /// Turns to look from a given way, with `pivot` staying on its pixel.
    pub fn look(&mut self, azimuth: f64, tilt: f64, pivot: [f64; 3]) {
        self.turn_to(looking(azimuth, tilt), pivot);
    }

    fn turn_to(&mut self, turn: DQuat, pivot: [f64; 3]) {
        let (before, after) = (basis(self.turn), basis(turn));
        let d = DVec3::from(self.centre) - DVec3::from(pivot);
        let moved: DVec3 = before.iter().zip(after).map(|(a, b)| b * d.dot(*a)).sum();
        self.centre = (DVec3::from(pivot) + moved).into();
        self.turn = turn;
    }

    /// Part of the way to another camera, for smooth moves: 0 is here and 1 is there.
    pub fn towards(&self, to: &Self, t: f64) -> Self {
        let mix = |a: f64, b: f64| a + (b - a) * t;
        // Turned over, the board goes sideways like a page, whichever way round the angles are.
        let sideways = DQuat::from_rotation_y(1e-6);
        let end = if self.turn.dot(to.turn).abs() < 1e-6 {
            to.turn * sideways
        } else {
            to.turn
        };
        Self {
            centre: [0, 1, 2].map(|i| mix(self.centre[i], to.centre[i])),
            scale: self.scale * (to.scale / self.scale).powf(t),
            lens: mix(self.lens, to.lens),
            turn: if t >= 1.0 { to.turn } else { self.turn.slerp(end, t) },
        }
    }
}
