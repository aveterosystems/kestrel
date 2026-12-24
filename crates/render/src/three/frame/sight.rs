//! Where the viewer is, and what they see of the board. All in millimetres from the scene's origin.

use bytemuck::Zeroable;
use ecad_model::*;
use glam::DVec3;

use super::Globals;
use crate::three::{
    cut::Saw,
    scene::Scene,
    view::{Axis, View},
};

/// Below this the viewer is endlessly far, and the picture has no perspective.
const FLAT: f64 = 1e-12;

/// How the camera sees the board.
pub struct Sight {
    /// The picture in pixels.
    size: [u32; 2],
    /// Right, up and towards the viewer.
    axes: [DVec3; 3],
    /// The place in the middle of the picture.
    pub centre: DVec3,
    /// How much nearer a millimetre towards the viewer is, as a share of the whole distance.
    pull: f64,
    /// Pixels for each millimetre at the centre.
    pub scale: f64,
}

impl Sight {
    /// What the camera sees in a picture that is a `share` of the size.
    pub fn new(scene: &Scene, view: &View, size: [u32; 2], share: u32) -> Self {
        let (camera, origin, unit) = (&view.camera, scene.flat.origin, MM as f64);
        // The same share of the distance is the same in either picture.
        let whole = size.map(|s| s * share);
        Self {
            size,
            axes: camera.axes().map(DVec3::from),
            centre: DVec3::new(
                (camera.centre[0] - origin.x as f64) / unit,
                (camera.centre[1] - origin.y as f64) / unit,
                camera.centre[2] / unit,
            ),
            pull: camera.pull(whole) * unit,
            scale: camera.scale * unit / share as f64,
        }
    }

    fn half(&self) -> [f64; 2] {
        self.size.map(|s| s as f64 / 2.0)
    }

    /// What the camera decides, for a scene that fills the box from `low` to `high`. The rest is zero.
    pub fn globals(&self, low: DVec3, high: DVec3) -> Globals {
        let [right, up, towards] = self.axes;
        let (half, pull, unit) = (self.half(), self.pull, MM as f64);
        let [far, close] = self.depth(low, high);
        // Depth runs from one at what is nearest to zero at what is furthest.
        let a = (1.0 - pull * close) / (close - far);
        let row = |v: DVec3, by: f64, add: f64| [v.x * by, v.y * by, v.z * by, add].map(|v| v as f32);
        let nanos = [(self.centre.x * unit).round(), (self.centre.y * unit).round()];
        let reach = i32::MAX as f64 / 2.0;
        Globals {
            x: row(right, self.scale / half[0], 0.0),
            y: row(up, self.scale / half[1], 0.0),
            z: row(towards, a, -a * far),
            w: row(towards, -pull, 1.0),
            centre: nanos.map(|v| v.clamp(-reach, reach) as i32),
            part: [
                (self.centre.x * unit - nanos[0]) as f32,
                (self.centre.y * unit - nanos[1]) as f32,
            ],
            half: half.map(|v| v as f32),
            height: self.centre.z as f32,
            eye: if pull > FLAT {
                (towards / pull).extend(1.0).as_vec4().to_array()
            } else {
                towards.extend(0.0).as_vec4().to_array()
            },
            ..Globals::zeroed()
        }
    }

    /// How near the furthest and the nearest corner of a box are, counted from the centre towards the viewer.
    fn depth(&self, low: DVec3, high: DVec3) -> [f64; 2] {
        let (mut far, mut close) = (f64::MAX, f64::MIN);
        for k in 0..8 {
            let pick = |i: usize| if k >> i & 1 == 0 { low[i] } else { high[i] };
            let d = (DVec3::new(pick(0), pick(1), pick(2)) - self.centre).dot(self.axes[2]);
            (far, close) = (far.min(d), close.max(d));
        }
        // Whatever is nearer than a fiftieth of the distance to the middle is not drawn.
        if self.pull > FLAT {
            close = close.min(0.98 / self.pull);
        }
        [far, close.max(far + 1e-3)]
    }

    /// The part of a board from `all` that is in the picture between two heights, `slack` pixels more on each side.
    pub fn window(&self, heights: [f64; 2], slack: f64, all: [[f64; 2]; 2]) -> ([f64; 2], [f64; 2]) {
        let half = self.half();
        let (mut min, mut max) = ([f64::MAX; 2], [f64::MIN; 2]);
        for z in heights {
            for k in 0..4 {
                let to = |i: usize| {
                    if k >> i & 1 == 0 {
                        -half[i] - slack
                    } else {
                        half[i] + slack
                    }
                };
                // Past the horizon there is no end to what is in view.
                let Some(p) = self.on([to(0), to(1)], z) else {
                    return (all.map(|a| a[0]), all.map(|a| a[1]));
                };
                (0..2).for_each(|i| (min[i], max[i]) = (min[i].min(p[i]), max[i].max(p[i])));
            }
        }
        let within = |v: [f64; 2]| [0, 1].map(|i| v[i].clamp(all[i][0], all[i][1]));
        (within(min), within(max))
    }

    /// Pixels for each millimetre at the nearest corner of a window, which is the largest.
    pub fn nearest(&self, min: [f64; 2], max: [f64; 2], heights: [f64; 2]) -> f64 {
        let mut most = f64::MIN;
        for k in 0..8 {
            let at = |i: usize| if k >> i & 1 == 0 { min[i] } else { max[i] };
            let p = DVec3::new(at(0), at(1), heights[k >> 2]);
            most = most.max((p - self.centre).dot(self.axes[2]));
        }
        self.scale / (1.0 - self.pull * most).max(0.02)
    }

    /// Where the line of sight through a place in the picture starts and which way it goes, in pixels from its middle.
    fn ray(&self, [x, y]: [f64; 2]) -> (DVec3, DVec3) {
        let [right, up, towards] = self.axes;
        let through = self.centre + right * (x / self.scale) + up * (y / self.scale);
        if self.pull > FLAT {
            let eye = self.centre + towards / self.pull;
            (eye, through - eye)
        } else {
            (through + towards * 1e4, -towards)
        }
    }

    /// Where the line of sight through a place in the picture meets a height.
    fn on(&self, at: [f64; 2], z: f64) -> Option<DVec3> {
        let (from, way) = self.ray(at);
        let t = (z - from.z) / way.z;
        (way.z.abs() > 1e-9 && t > 0.0).then(|| from + way * t)
    }

    /// Pixels for each millimetre there, unless something this large is out of the picture.
    pub fn sees(&self, middle: DVec3, reach: f64) -> Option<f64> {
        let d = middle - self.centre;
        let w = 1.0 - self.pull * d.dot(self.axes[2]);
        let least = self.pull * reach;
        if w + least <= 0.0 {
            return None;
        }
        // Nearer than its own size there is no telling, so it is drawn.
        let scale = self.scale / (w - least).max(0.02);
        let away =
            |axis: DVec3, half: f64| w > 2.0 * least && (d.dot(axis).abs() - reach) * self.scale > half * (w + least);
        let half = self.half();
        (!away(self.axes[0], half[0]) && !away(self.axes[1], half[1])).then_some(scale)
    }

    /// The stretch of a cut that is in view, unless there is no telling.
    pub fn along(&self, saw: &Saw) -> Option<[f64; 2]> {
        let half = self.half();
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for k in 0..4 {
            let to = |i: usize| if k >> i & 1 == 0 { -half[i] } else { half[i] };
            let (from, way) = self.ray([to(0), to(1)]);
            let (from_cut, w) = (saw.at - from[saw.across()], way[saw.across()]);
            let t = from_cut / w;
            if w.abs() < 1e-9 || t <= 0.0 {
                return None;
            }
            let p = from + way * t;
            let v = if saw.axis == Axis::X { p.y } else { p.x };
            (lo, hi) = (lo.min(v), hi.max(v));
        }
        Some([lo, hi])
    }

    /// Whether the viewer looks down on the board.
    pub fn above(&self) -> bool {
        self.axes[2].z >= 0.0
    }

    /// The height the viewer is at, unless they are endlessly far.
    pub fn eye(&self) -> Option<f64> {
        (self.pull > FLAT).then(|| self.centre.z + self.axes[2].z / self.pull)
    }

    /// Whether the viewer is above a height.
    pub fn over(&self, z: f64) -> bool {
        self.eye().map_or(self.axes[2].z > 0.0, |e| e > z)
    }

    /// How long something upright looks: 0 from straight above and 1 from the side.
    pub fn slant(&self) -> f64 {
        (1.0 - self.axes[2].z.powi(2)).max(0.0).sqrt()
    }
}
