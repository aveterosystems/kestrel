//! The magnetic field that the current of a loop makes on a plane over or under the board.
//!
//! `biot_savart` adds it up over every piece of the solved current. That is the field of a steady current, and
//! [`static_within`] says how far out it holds for one that swings.

use std::{f64::consts::PI, ops::RangeInclusive};

use ecad_model::Rect;

use super::{biot_savart::Gathered, radiation::LIGHT};
use crate::loops::{Currents, LoopResult, length};

/// How finely the map is drawn: samples in one distance to the plane, and at most this many in a row.
const FINE: f64 = 3.0;
const MOST: f64 = 250.0;
/// How far past the copper that was looked at the map reaches, in distances to the plane. The field of a dipole is
/// 30 dB down there.
const PAST: f64 = 3.0;
/// The strongest place is looked for once more round the strongest sample, this much finer.
const CLOSER: f64 = 4.0;
/// The lowest height in metres. Parts are taken as metal 0.2 mm over the board (`loops::laying`), and nearer than this
/// that choice, and not the layout, would decide the field.
const LOWEST_HEIGHT: f64 = 1e-3;

/// The field over the board, for one ampere in the loop.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldMap {
    /// The first sample, on the board in nanometres, and from one to the next.
    pub corner: [f64; 2],
    pub step: f64,
    pub columns: usize,
    /// How strong the field is in amperes a metre, whichever way it points. `NaN` past where a steady current's field
    /// holds.
    pub field: Vec<f32>,
    /// Where it is strongest, on the board in nanometres, and how strong there.
    pub strongest: ([f64; 2], f64),
}

/// How far from its loop, in metres, the field of a steady current is within 1 dB of the true one at `hertz`.
///
/// A small loop's field along its axis is √(1 + x²) of the steady one, and across it √(1 − x² + x⁴), with x = 2πr/λ
/// (C. A. Balanis, *Antenna Theory*, 3rd ed., Wiley 2005, §5.2). At x = ½ that is +0.97 dB and −0.90 dB.
pub fn static_within(hertz: f64) -> f64 {
    LIGHT / (4.0 * PI * hertz)
}

/// The heights in metres that the field of a loop is worked out at, for a current at `hertz`.
///
/// No less than two squares of the coarser grid. And no more than twice as far as copper round the loop was looked at:
/// a plane that goes on past it would add up to 2.4 dB there (loops/tests_field.rs), and more higher up.
pub fn heights(result: &LoopResult, hertz: f64) -> RangeInclusive<f64> {
    let highest = (2.0 * result.around).min(static_within(hertz));
    LOWEST_HEIGHT.max(2.0 * result.currents[1].side)..=highest
}

/// The field at a depth below the top copper, in metres and negative above the board, over the part of `area` where
/// there is some to see. `None` if the plane is further than `within` metres from the loop everywhere, or `area` is
/// nowhere near it.
pub fn field_map(currents: &Currents, depth: f64, area: Rect, within: f64) -> Option<FieldMap> {
    let centre = currents.centre();
    if (centre[2] - depth).abs() >= within {
        return None;
    }
    let gathered = Gathered::new(currents, depth);
    let nearest = gathered.nearest();
    let rows = currents
        .levels
        .first()
        .map_or(0, |l| l.squares.len() / currents.columns);
    let long = [currents.columns, rows].map(|n| n as f64 * currents.side);
    let to = [[area.min.x, area.max.x], [area.min.y, area.max.y]];
    let ends = [0, 1].map(|k| {
        let [low, high] = to[k].map(|v| (v as f64 - currents.corner[k]) * 1e-9);
        [low.max(-PAST * nearest), high.min(long[k] + PAST * nearest)]
    });
    let wide = ends.map(|[low, high]| high - low);
    if wide.iter().any(|w| *w <= 0.0) {
        return None;
    }
    let step = (nearest / FINE).max(wide[0].max(wide[1]) / MOST);
    let count = wide.map(|w| (w / step).ceil() as usize + 1);
    let first = [ends[0][0], ends[1][0]];
    let is_near = |at: [f64; 2]| {
        let away = [at[0] - centre[0], at[1] - centre[1], depth - centre[2]];
        length(away) < within
    };
    let field = gathered.over(first, step, count, is_near);
    let (best, _) = (field.iter().enumerate())
        .filter(|(_, v)| v.is_finite())
        .max_by(|a, b| a.1.total_cmp(b.1))?;
    let around = [best % count[0], best / count[0]];
    let closer = step / CLOSER;
    let from = [0, 1].map(|k| first[k] + around[k] as f64 * step - CLOSER * closer);
    let row = 2 * CLOSER as usize + 1;
    let near = gathered.over(from, closer, [row; 2], is_near);
    let (best, most) = (near.iter().enumerate())
        .filter(|(_, v)| v.is_finite())
        .max_by(|a, b| a.1.total_cmp(b.1))?;
    let on_board = |at: [f64; 2]| [0, 1].map(|k| at[k] * 1e9 + currents.corner[k]);
    Some(FieldMap {
        corner: on_board(first),
        step: step * 1e9,
        columns: count[0],
        field,
        strongest: (
            on_board([
                from[0] + (best % row) as f64 * closer,
                from[1] + (best / row) as f64 * closer,
            ]),
            f64::from(*most),
        ),
    })
}

/// The field at one place, `at` on the board in nanometres and `depth` in metres.
pub fn field_at(currents: &Currents, depth: f64, at: [f64; 2]) -> f64 {
    let at = [0, 1].map(|k| (at[k] - currents.corner[k]) * 1e-9);
    length(Gathered::new(currents, depth).at(at))
}

impl FieldMap {
    /// The field at a place on the board, between the four samples round it.
    pub fn at(&self, at: [f64; 2]) -> Option<f64> {
        let place = [0, 1].map(|k| (at[k] - self.corner[k]) / self.step);
        let rows = self.field.len() / self.columns;
        let is_on = place[0] >= 0.0 && place[1] >= 0.0;
        let [column, row] = place.map(|v| v as usize);
        if !is_on || column + 1 >= self.columns || row + 1 >= rows {
            return None;
        }
        let [x, y] = [place[0].fract(), place[1].fract()];
        let sample = |c: usize, r: usize| f64::from(self.field[(row + r) * self.columns + column + c]);
        let upper = sample(0, 0) * (1.0 - x) + sample(1, 0) * x;
        let lower = sample(0, 1) * (1.0 - x) + sample(1, 1) * x;
        Some(upper * (1.0 - y) + lower * y).filter(|v| v.is_finite())
    }
}
