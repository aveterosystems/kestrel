//! Chamfers and fillets.
//!
//! Ported from `chamferFilletPolygon` in KiCad's `libs/kimath/src/geometry/corner_operations.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Nm, Point};

use super::Region;
use crate::outline::{Ring, point, segments_of_turn};

/// A corner, with the ways to the corners before and after it as lengths of one.
struct Turn {
    at: (f64, f64),
    before: (f64, f64),
    after: (f64, f64),
    /// Half the length of the shorter side: the most that may be taken off.
    most: f64,
}

/// Nothing for a corner in the middle of a straight line.
fn turn_at(ring: &Ring, n: usize) -> Option<Turn> {
    let here = ring[n];
    let to = |p: Point| ((p - here).x as f64, (p - here).y as f64);
    let (a, b) = (
        to(ring[(n + ring.len() - 1) % ring.len()]),
        to(ring[(n + 1) % ring.len()]),
    );
    let (length_a, length_b) = (a.0.hypot(a.1), b.0.hypot(b.1));
    let straight = a.0 + b.0 == 0.0 && a.1 + b.1 == 0.0;
    (length_a > 0.0 && length_b > 0.0 && !straight).then(|| Turn {
        at: (here.x as f64, here.y as f64),
        before: (a.0 / length_a, a.1 / length_a),
        after: (b.0 / length_b, b.1 / length_b),
        most: length_a.min(length_b) / 2.0,
    })
}

fn add_chamfer(ring: &mut Ring, turn: &Turn, size: f64) {
    let cut = size.min(turn.most);
    for way in [turn.before, turn.after] {
        ring.push(point(turn.at.0 + cut * way.0, turn.at.1 + cut * way.1));
    }
}

fn add_fillet(ring: &mut Ring, turn: &Turn, radius: f64, tolerance: Nm) {
    let (a, b) = (turn.before, turn.after);
    let cosine = (a.0 * b.0 + a.1 * b.1).clamp(-1.0, 1.0);
    // The radius for each unit of length taken off a side.
    let slope = (2.0 / (1.0 + cosine) - 1.0).sqrt();
    if !slope.is_finite() || slope <= 0.0 {
        return;
    }
    let radius = radius.min(turn.most * slope);
    let taken = radius / slope;
    let middle = (a.0 + b.0, a.1 + b.1);
    let away = radius / ((1.0 - cosine) / 2.0).sqrt() / middle.0.hypot(middle.1);
    let centre = (turn.at.0 + away * middle.0, turn.at.1 + away * middle.1);
    let start = (turn.at.0 + taken * a.0 - centre.0, turn.at.1 + taken * a.1 - centre.1);
    let end = (turn.at.0 + taken * b.0 - centre.0, turn.at.1 + taken * b.1 - centre.1);
    let angle = (start.0 * end.1 - start.1 * end.0).atan2(start.0 * end.0 + start.1 * end.1);
    let count = segments_of_turn(radius, angle, tolerance);
    for n in 0..=count {
        let (sin, cos) = (angle * n as f64 / count as f64).sin_cos();
        let p = point(
            centre.0 + start.0 * cos - start.1 * sin,
            centre.1 + start.0 * sin + start.1 * cos,
        );
        if ring.last() != Some(&p) {
            ring.push(p);
        }
    }
}

impl Region {
    fn with_corners(&self, add: impl Fn(&mut Ring, &Turn)) -> Self {
        let smoothed = |ring: &Ring| {
            let mut out = Ring::with_capacity(ring.len() * 2);
            for turn in (0..ring.len()).filter_map(|n| turn_at(ring, n)) {
                add(&mut out, &turn);
            }
            out
        };
        Self {
            rings: self.rings.iter().map(smoothed).filter(|r| r.len() > 2).collect(),
        }
    }

    /// Every corner cut off, `size` along each side but never more than half of it.
    pub fn chamfered(&self, size: Nm) -> Self {
        self.with_corners(|ring, turn| add_chamfer(ring, turn, size as f64))
    }

    /// Every corner made round, with a smaller radius where the sides are too short for it.
    pub fn filleted(&self, radius: Nm, tolerance: Nm) -> Self {
        self.with_corners(|ring, turn| add_fillet(ring, turn, radius as f64, tolerance))
    }
}
