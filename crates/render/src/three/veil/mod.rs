//! What stands in the air round the board, for the board to be seen through: a field on a plane over or under it, and
//! the doughnut that says which way something radiates.
//!
//! This makes their corners and triangles. `render::veils` draws them, with the program in `veil.wgsl`.

#[cfg(test)]
mod tests;

use std::f64::consts::PI;

use bytemuck::{Pod, Zeroable};
use ecad_model::MM;

use crate::{
    board::Scene,
    three::{camera::Volume, stack::Stack},
};

/// Steps from one end of a doughnut's axis to the other, and round it.
const DOWN: u32 = 48;
const ROUND: u32 = 96;

/// Values on a plane over or under the board.
pub struct Sheet<'a> {
    /// The first sample on the board in nanometres, and from one to the next.
    pub corner: [f64; 2],
    pub step: f64,
    pub columns: usize,
    /// Each as a share of the scale. There is nothing where one is not a number.
    pub values: &'a [f32],
    /// Nanometres over the top copper, or under the bottom one.
    pub height: f64,
    pub below: bool,
    /// From one contour line to the next, as a share of the scale.
    pub contour: f32,
}

/// The pattern of a small dipole: as far from its middle each way as it radiates that way.
#[derive(Clone, Copy, Debug)]
pub struct Doughnut {
    /// On the board, half way through it.
    pub middle: [f64; 2],
    /// Where nothing goes, one long, with the last number up out of the board.
    pub axis: [f64; 3],
    /// Nanometres where it is widest.
    pub radius: f64,
}

/// Both, ready for the graphics card.
#[derive(Debug)]
pub struct Veils {
    pub(super) sheet: Mesh,
    pub(super) round: Mesh,
    pub(super) contour: f32,
    pub doughnut: Option<Doughnut>,
    /// The room they take in nanometres, with the board in one piece.
    pub volume: Volume,
}

#[derive(Debug, Default)]
pub(super) struct Mesh {
    pub corners: Vec<Corner>,
    pub indices: Vec<u32>,
}

/// As `Veil` in `veil.wgsl` reads it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(super) struct Corner {
    /// Millimetres from the scene's origin, and up from the middle of the board.
    pub at: [f32; 3],
    /// Whether it goes up with the top of the board as that is pulled apart (1), down with the bottom (-1), or stays.
    pub stands: f32,
    pub normal: [f32; 3],
    /// Of a sheet the value there, and of a doughnut how far along the axis it is.
    pub value: f32,
}

impl Veils {
    /// Many thousand corners, so it belongs on a background thread.
    pub fn new(scene: &Scene, sheet: Option<Sheet>, doughnut: Option<Doughnut>) -> Self {
        let origin = [scene.origin.x, scene.origin.y].map(|v| v as f64);
        let [top, bottom] = Stack::new(&scene.board).lands();
        let contour = sheet.as_ref().map_or(0.0, |s| s.contour);
        let sheet = sheet.map(|s| {
            let up = s.height / MM as f64;
            flat(&s, origin, if s.below { bottom - up } else { top + up })
        });
        let round = doughnut.map(|d| round(&d, origin));
        let mut volume = Volume::EMPTY;
        for corner in [&sheet, &round].into_iter().flatten().flat_map(|m| &m.corners) {
            let [x, y, z] = corner.at.map(|v| f64::from(v) * MM as f64);
            volume.add([x + origin[0], y + origin[1], z]);
        }
        Self {
            sheet: sheet.unwrap_or_default(),
            round: round.unwrap_or_default(),
            doughnut,
            contour,
            volume,
        }
    }
}

impl Doughnut {
    /// Places along the line where it is widest, in nanometres. The last number is up from the middle of the board.
    pub fn widest(&self) -> impl Iterator<Item = [f64; 3]> {
        let (across, other) = glam::DVec3::from(self.axis)
            .normalize_or(glam::DVec3::Z)
            .any_orthonormal_pair();
        let middle = glam::DVec3::new(self.middle[0], self.middle[1], 0.0);
        let radius = self.radius;
        (0..ROUND).map(move |i| {
            let (s, c) = (2.0 * PI * f64::from(i) / f64::from(ROUND)).sin_cos();
            (middle + (across * c + other * s) * radius).to_array()
        })
    }
}

/// Two triangles between four samples that are all there.
fn flat(sheet: &Sheet, origin: [f64; 2], z: f64) -> Mesh {
    let (columns, values) = (sheet.columns.max(1), sheet.values);
    let at = |i: usize| {
        let place = [i % columns, i / columns];
        [0, 1].map(|k| ((sheet.corner[k] - origin[k] + place[k] as f64 * sheet.step) / MM as f64) as f32)
    };
    let corners = values.iter().enumerate().map(|(i, value)| Corner {
        at: [at(i)[0], at(i)[1], z as f32],
        stands: if sheet.below { -1.0 } else { 1.0 },
        normal: [0.0, 0.0, 1.0],
        value: if value.is_finite() { *value } else { 0.0 },
    });
    let rows = values.len() / columns;
    let squares = (1..rows).flat_map(|row| (1..columns).map(move |column| row * columns + column));
    let whole = squares
        .map(|last| [last - columns - 1, last - columns, last - 1, last])
        .filter(|four| four.iter().all(|i| values[*i].is_finite()));
    Mesh {
        corners: corners.collect(),
        indices: whole
            .flat_map(|[a, b, c, d]| [a, b, d, a, d, c].map(|i| i as u32))
            .collect(),
    }
}

fn round(doughnut: &Doughnut, origin: [f64; 2]) -> Mesh {
    let axis = glam::DVec3::from(doughnut.axis).normalize_or(glam::DVec3::Z);
    let (across, other) = axis.any_orthonormal_pair();
    let middle = [0, 1].map(|k| (doughnut.middle[k] - origin[k]) / MM as f64);
    let corner = |down: u32, round: u32| {
        let (sin, along) = (PI * f64::from(down) / f64::from(DOWN)).sin_cos();
        let (s, c) = (2.0 * PI * f64::from(round) / f64::from(ROUND)).sin_cos();
        let out = across * c + other * s;
        let way = out * sin + axis * along;
        // Where the surface is as far out as the sine of its angle, this is square to it.
        let normal = way * sin - (out * along - axis * sin) * along;
        let at = way * sin * doughnut.radius / MM as f64;
        Corner {
            at: [at.x + middle[0], at.y + middle[1], at.z].map(|v| v as f32),
            stands: 0.0,
            normal: normal.as_vec3().to_array(),
            value: along as f32,
        }
    };
    let row = ROUND + 1;
    let squares = (0..DOWN).flat_map(|down| (0..ROUND).map(move |round| down * row + round));
    Mesh {
        corners: (0..=DOWN)
            .flat_map(|down| (0..=ROUND).map(move |round| corner(down, round)))
            .collect(),
        indices: squares
            .flat_map(|a| [a, a + 1, a + row + 1, a, a + row + 1, a + row])
            .collect(),
    }
}
