//! Taking out the corners that pushed lines no longer need, where a shorter plain way has room.
//!
//! Ported in spirit from `OPTIMIZER::mergeFull` and `OPTIMIZER::mergeObtuse` in KiCad's
//! `pcbnew/router/pns_optimizer.cpp`.
//! Copyright (C) 2013-2014 CERN, Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::Point;

use super::hits::{Drivers, Own};
use super::piece::Piece;
use super::{Pushed, Pusher};
use crate::shape::{Corners, Path};
use crate::tool::Pen;

/// How many legs one plain way may take the place of.
const WINDOW: usize = 6;

impl Pusher {
    /// Every line that this push has moved, with fewer corners where there is room.
    pub(super) fn smooth(&mut self, state: &mut Pushed, drivers: Drivers) {
        for n in 0..state.lines.len() {
            if state.lines[n].rank > 0 {
                let smoothed = self.smoothed(state, drivers, n);
                state.lines[n].path = smoothed;
            }
        }
    }

    /// From each place, a plain way to the furthest place ahead that it is no longer to and that has room.
    fn smoothed(&mut self, state: &Pushed, drivers: Drivers, n: usize) -> Path {
        let (pen, points) = (state.lines[n].pen, state.lines[n].path.points().to_vec());
        let mut new = vec![points[0]];
        let mut k = 0;
        while k + 1 < points.len() {
            let from = new[new.len() - 1];
            let last = (k + WINDOW).min(points.len() - 1);
            let shortcut = (k + 2..=last).rev().find_map(|to| {
                let before = from.distance(points[k + 1]) + length(&points[k + 1..=to]);
                let ways = Corners::FortyFive.ways(from, points[to]).into_iter().flatten();
                let mut ways = ways.filter(|way| way.length() <= before + 1.0);
                let way = ways.find(|way| way.legs().all(|(a, b)| self.is_free(state, drivers, n, pen, (a, b))))?;
                Some((to, way))
            });
            match shortcut {
                Some((to, way)) => {
                    new.extend(way.corner);
                    new.push(points[to]);
                    k = to;
                }
                None => {
                    new.push(points[k + 1]);
                    k += 1;
                }
            }
        }
        Path::through(new)
    }

    fn is_free(&mut self, state: &Pushed, drivers: Drivers, n: usize, pen: Pen, (a, b): (Point, Point)) -> bool {
        self.hit_of(state, drivers, &Piece::Leg(pen, a, b), Own::Line(n))
            .is_none()
    }
}

fn length(points: &[Point]) -> f64 {
    points.windows(2).map(|w| w[0].distance(w[1])).sum()
}
