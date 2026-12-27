//! The tracks beside the middle line, and how each leads in from where it starts and out to where it ends: straight
//! on until past all pads, then to its lane at 45 degrees. Those next to each other turn one after the other, so that
//! they keep apart on the slant as well.

use std::f64::consts::SQRT_2;

use ecad_model::Point;

use super::Lanes;
use crate::shape::{offset, square_to};

/// Where tracks start or end, as seen from the middle line.
#[derive(Clone, Copy)]
pub(super) struct Side<'a> {
    pub at: &'a [Point],
    /// How far their pads reach out along the middle line.
    pub reach: f64,
}

/// Places by how far they are along a leg and to the left of it.
struct Frame {
    start: Point,
    along: (f64, f64),
}

/// How the tracks lead in: where each leaves its own line and where it is in its lane, both along the first leg.
struct Leads {
    turns: Vec<(f64, f64)>,
    /// Where the last of them is in its lane.
    done: f64,
}

/// The track of each net along a middle line. `None` when a leg of it is too short for them to lead in and out and
/// to turn side by side, or when they would have to cross.
pub(super) fn tracks(middle: &[Point], from: Side, to: Option<Side>, lanes: &Lanes) -> Option<Vec<Vec<Point>>> {
    let (first, last) = (middle.first_chunk::<2>()?, middle.last_chunk::<2>()?);
    let side = side_of(first, from.at);
    let offsets: Vec<f64> = lanes.offsets.iter().map(|by| by * side).collect();
    let start = Frame::new(first[0], first[1]);
    let lead_in = start.leads(from, &offsets, lanes)?;
    let back: Vec<f64> = offsets.iter().map(|by| -by).collect();
    let end = Frame::new(last[1], last[0]);
    let lead_out = match to {
        Some(to) => Some((to, end.leads(to, &back, lanes)?)),
        None => None,
    };
    let done = lead_out.as_ref().map_or(0.0, |(_, leads)| leads.done);
    if !fits(middle, lanes.half(), lead_in.done, done) {
        return None;
    }
    let track = |n: usize| {
        let mut track = offset(middle, offsets[n]);
        let ends = track.len() - 1;
        if let Some((to, leads)) = &lead_out {
            track.truncate(ends);
            track.extend(end.lead(to.at[n], leads.turns[n], back[n]).into_iter().rev());
        }
        track.splice(..1, start.lead(from.at[n], lead_in.turns[n], offsets[n]));
        track.dedup();
        track
    };
    Some((0..offsets.len()).map(track).collect())
}

/// How long the first leg has to be for the tracks to come into their lanes on it, going `way` from between them.
/// `None` when they would have to cross.
pub(super) fn lead_length(start: Point, way: (f64, f64), from: Side, lanes: &Lanes) -> Option<f64> {
    let frame = Frame { start, along: way };
    let side = frame.side_of(from.at);
    let offsets: Vec<f64> = lanes.offsets.iter().map(|by| by * side).collect();
    Some(frame.leads(from, &offsets, lanes)?.done)
}

/// How far before and after a corner the innermost track turns.
pub(super) fn setback(a: Point, b: Point, c: Point, half: f64) -> f64 {
    let (p, q) = (way(a, b), way(b, c));
    let cos = (p.0 * q.0 + p.1 * q.1).clamp(-1.0, 1.0);
    // The tangent of half the turn.
    half * ((1.0 - cos) / (1.0 + cos).max(1e-9)).sqrt()
}

impl Lanes {
    /// From the middle line to the middle of the outermost track.
    pub fn half(&self) -> f64 {
        self.offsets.last().copied().unwrap_or(0.0)
    }

    /// From edge to edge of all of them.
    pub fn whole(&self) -> f64 {
        let widths = (self.widths.first(), self.widths.last());
        let ends = widths.0.unwrap_or(&0) + widths.1.unwrap_or(&0);
        self.half() * 2.0 + ends as f64 / 2.0
    }
}

/// A unit step from `a` toward `b`.
pub(super) fn way(a: Point, b: Point) -> (f64, f64) {
    let (x, y) = square_to(a, b);
    (y, -x)
}

/// Whether every leg is long enough for the turns at its ends, and the first and last for what leads in and out.
fn fits(middle: &[Point], half: f64, lead_in: f64, lead_out: f64) -> bool {
    let legs = middle.len() - 1;
    let turn = |n: usize| match middle[..].get(n.wrapping_sub(1)..n + 2) {
        Some(&[a, b, c]) => setback(a, b, c, half),
        _ => 0.0,
    };
    (0..legs).all(|n| {
        let start = if n == 0 { lead_in } else { turn(n) };
        let end = if n + 1 == legs { lead_out } else { turn(n + 1) };
        start + end <= middle[n].distance(middle[n + 1]) + 2.0
    })
}

/// 1 when the row goes from the right of the first leg to its left, and -1 when it goes the other way.
pub(super) fn side_of(first: &[Point; 2], row: &[Point]) -> f64 {
    Frame::new(first[0], first[1]).side_of(row)
}

impl Frame {
    fn new(start: Point, next: Point) -> Self {
        Self {
            start,
            along: way(start, next),
        }
    }

    fn side_of(&self, row: &[Point]) -> f64 {
        let ends = row.first().zip(row.last());
        let goes_left = ends.is_none_or(|(first, last)| self.see(*last).1 >= self.see(*first).1);
        if goes_left { 1.0 } else { -1.0 }
    }

    fn see(&self, at: Point) -> (f64, f64) {
        let (dx, dy) = ((at.x - self.start.x) as f64, (at.y - self.start.y) as f64);
        let (x, y) = self.along;
        (dx * x + dy * y, dy * x - dx * y)
    }

    fn place(&self, (along, left): (f64, f64)) -> Point {
        let (x, y) = self.along;
        Point::new(
            self.start.x + (x * along - y * left).round() as i64,
            self.start.y + (y * along + x * left).round() as i64,
        )
    }

    /// From the pad to the lane.
    fn lead(&self, at: Point, (leaves, joins): (f64, f64), lane: f64) -> Vec<Point> {
        let (along, left) = self.see(at);
        if (lane - left).abs() < 2.0 {
            return vec![at];
        }
        let mut lead = vec![at];
        if leaves - along > 1.0 {
            lead.push(self.place((leaves, left)));
        }
        lead.push(self.place((joins, lane)));
        lead
    }

    fn leads(&self, from: Side, offsets: &[f64], lanes: &Lanes) -> Option<Leads> {
        let seen: Vec<(f64, f64)> = from.at.iter().map(|&at| self.see(at)).collect();
        let mut order: Vec<usize> = (0..seen.len()).collect();
        order.sort_by(|&a, &b| offsets[a].total_cmp(&offsets[b]));
        if order.windows(2).any(|two| seen[two[0]].1 >= seen[two[1]].1) {
            return None;
        }
        let step = |n: usize| offsets[n] - seen[n].1;
        let farthest = seen.iter().map(|at| at.0).fold(0.0, f64::max);
        let widest = lanes.widths.iter().max().copied().unwrap_or(0) as f64;
        let past = farthest + from.reach + widest;
        let mut leaves = vec![past; seen.len()];
        // Of two that go the same way, the one behind has to leave so much later.
        let mut hold_back = |n: usize, before: usize| {
            let between = (seen[n].1 - seen[before].1).abs();
            let later = lanes.apart[n][before] * SQRT_2 - between;
            leaves[n] = past.max(leaves[before] + later);
        };
        for two in order.windows(2).filter(|two| step(two[0]) < 0.0 && step(two[1]) < 0.0) {
            hold_back(two[1], two[0]);
        }
        for two in order
            .windows(2)
            .rev()
            .filter(|two| step(two[0]) > 0.0 && step(two[1]) > 0.0)
        {
            hold_back(two[0], two[1]);
        }
        let turns = (0..seen.len()).map(|n| (leaves[n], leaves[n] + step(n).abs()));
        let turns: Vec<(f64, f64)> = turns.collect();
        let bent = (0..seen.len()).filter(|&n| step(n).abs() >= 2.0);
        let done = bent.map(|n| turns[n].1).fold(farthest, f64::max);
        Some(Leads { turns, done })
    }
}
