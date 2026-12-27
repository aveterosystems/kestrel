//! The pads that pins stand on, and the holes in the board under a part.

use ecad_model::{Footprint, PadKind, to_mm};
use ecad_render::three::pads;

/// A pad as the description sees it: in millimetres from the footprint's origin, with y down.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Foot {
    pub number: String,
    pub at: [f64; 2],
    pub half: [f64; 2],
    /// How wide its hole is along x and y.
    pub hole: Option<Hole>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hole {
    pub at: [f64; 2],
    pub size: [f64; 2],
}

impl Hole {
    /// Whether something with a size and a shape fits through it.
    pub fn takes(self, [x, y]: [f64; 2], is_round: bool) -> bool {
        let [width, height] = self.size;
        let slack = 1e-3;
        match (width - height).abs() < 1e-6 && !is_round {
            true => x.hypot(y) <= width + slack,
            false => x <= width + slack && y <= height + slack,
        }
    }

    /// Whether a rectangle seen from above lies in it.
    pub fn holds(self, [min, max]: [[f64; 2]; 2]) -> bool {
        (0..2).all(|i| {
            min[i] >= self.at[i] - self.size[i] / 2.0 - 1e-3 && max[i] <= self.at[i] + self.size[i] / 2.0 + 1e-3
        })
    }
}

/// The pads that can have a pin. What lies in a bigger pad of the same number, such as a via that carries heat away, is
/// part of that pad.
pub(super) fn feet(footprint: &Footprint) -> Vec<Foot> {
    let is_kept = |pad: &&ecad_model::Pad| !pad.number.is_empty() && pad.kind != PadKind::Unplated;
    let source = footprint.pads.iter().filter(is_kept);
    let all: Vec<Foot> = pads::pads(footprint)
        .into_iter()
        .zip(source)
        .map(|(seen, pad)| Foot {
            number: seen.number.to_string(),
            at: [seen.at[0], -seen.at[1]],
            half: seen.half,
            hole: pad.drill.is_some().then(|| hole(footprint, pad)).flatten(),
        })
        .collect();
    let area = |foot: &Foot| foot.half[0] * foot.half[1];
    let is_in = |foot: &Foot, other: &Foot| {
        let near = |i: usize| (foot.at[i] - other.at[i]).abs() <= other.half[i];
        other.hole.is_none() && other.number == foot.number && area(other) > area(foot) && near(0) && near(1)
    };
    all.iter()
        .filter(|foot| !all.iter().any(|other| is_in(foot, other)))
        .cloned()
        .collect()
}

/// Every hole of the footprint, with those that only hold the part in place.
pub(super) fn holes(footprint: &Footprint) -> Vec<Hole> {
    footprint.pads.iter().filter_map(|pad| hole(footprint, pad)).collect()
}

fn hole(footprint: &Footprint, pad: &ecad_model::Pad) -> Option<Hole> {
    let (width, height) = pad.drill?;
    let (sin, cos) = (pad.angle - footprint.place.angle).to_radians().sin_cos();
    let size = [to_mm(width), to_mm(height)];
    // The model of a footprint on the bottom is turned over with it, so y keeps the sign that `pads` gives it.
    let down = if footprint.side == ecad_model::Side::Bottom {
        -1.0
    } else {
        1.0
    };
    Some(Hole {
        at: [to_mm(pad.at.x), down * to_mm(pad.at.y)],
        size: match (width - height).abs() {
            0 => size,
            _ => [
                size[0] * cos.abs() + size[1] * sin.abs(),
                size[0] * sin.abs() + size[1] * cos.abs(),
            ],
        },
    })
}
