//! A ring in space, followed over the surface it lies on.

use std::f64::consts::FRAC_PI_2;

use glam::{DVec2, DVec3};

use super::{Corner, Cut, area};
use crate::surface::{Place, Surface};

/// A ring on the surface, and how often it goes round each way before it is back.
pub(super) struct Loop {
    pub corners: Vec<Corner>,
    pub turns: [i32; 2],
}

/// A ring as it was followed, before it is put right at the poles.
struct Followed {
    corners: Vec<Corner>,
    /// Where the ring passes a pole: the place in the list just after it.
    poles: Vec<usize>,
    /// From the first corner to where it came back to it.
    moved: DVec2,
}

impl Cut<'_> {
    /// Follows a ring over the surface without jumping where the coordinates start again.
    pub(super) fn unroll(&self, points: &[DVec3]) -> Option<Loop> {
        let mut places: Vec<Place> = vec![];
        for &p in points {
            places.push(self.surface.find(p, places.last().copied()));
        }
        let Followed {
            mut corners,
            poles,
            moved,
        } = self.follow(points, &places)?;
        let turn = |d: f64, p: f64| if p > 0.0 { (d / p).round() as i32 } else { 0 };
        let mut turns = [turn(moved.x, self.period[0]), turn(moved.y, self.period[1])];
        if let (Some(&pole), true) = (poles.first(), turns[0] != 0) {
            // At a pole it may go round any number of times, so there it goes back to where it started.
            for c in &mut corners[pole..] {
                c.0.x += (-turns[0]) as f64 * self.period[0];
            }
            turns[0] = 0;
        }
        if let [a, b, ..] = poles[..]
            && self.period[0] > 0.0
            && area(&corners) * self.sign() < 1e-6
        {
            // Up and down between two poles: the filled side is the one that goes round the right way.
            let up = (corners[b - 1].0.y - corners[a].0.y).signum() as i32;
            for c in &mut corners[a..b] {
                c.0.x += (up * self.sign() as i32) as f64 * self.period[0];
            }
        }
        Some(Loop { corners, turns })
    }

    /// Starts at the first point that has both coordinates. `None` when there is none.
    fn follow(&self, points: &[DVec3], places: &[Place]) -> Option<Followed> {
        let period = self.period;
        let first = places.iter().position(|p| p.u.is_some())?;
        let start = DVec2::new(places[first].u?, places[first].v);
        let mut corners = vec![(start, points[first])];
        let mut poles = vec![];
        let mut last = start;
        let mut waiting: Option<(f64, DVec3)> = None;
        let count = points.len();
        for k in 1..=count {
            let i = (first + k) % count;
            let v = nearest_turn(places[i].v, last.y, period[1]);
            let Some(u) = places[i].u else {
                corners.push((DVec2::new(last.x, v), points[i]));
                waiting = Some((v, points[i]));
                last.y = v;
                continue;
            };
            let at = DVec2::new(nearest_turn(u, last.x, period[0]), v);
            if let Some((v, p)) = waiting.take() {
                poles.push(corners.len());
                corners.push((DVec2::new(at.x, v), p));
            } else if matches!(self.surface, Surface::Sphere(..)) && (at.x - last.x).abs() > 0.4 * period[0] {
                // Half a turn in one step can only be a pole between two points.
                let v = FRAC_PI_2.copysign(v);
                let p = self.surface.at(0.0, v);
                corners.push((DVec2::new(last.x, v), p));
                poles.push(corners.len());
                corners.push((DVec2::new(at.x, v), p));
            }
            last = at;
            if k < count {
                corners.push((at, points[i]));
            }
        }
        Some(Followed {
            corners,
            poles,
            moved: last - start,
        })
    }
}

/// The same place as `x`, as few turns as can be from `last`.
fn nearest_turn(x: f64, last: f64, period: f64) -> f64 {
    if period > 0.0 {
        x + ((last - x) / period).round() * period
    } else {
        x
    }
}
