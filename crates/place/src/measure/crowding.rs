//! Whether there is room for the tracks.
//!
//! Each line that joins two pins needs its length times the pitch of tracks, spread evenly over the box round it:
//! P. Spindler and F. M. Johannes, "Fast and accurate routing demand estimation for efficient routability-driven
//! placement", DATE 2007. What there is, is the board without pads, on each layer for signals.

use ecad_model::*;

use crate::scene::{Scene, Spot, area, moved};
use crate::search::anneal::Line;

/// The side of the squares it is worked out for.
const SQUARE: Nm = 2_000_000;
/// The share of the squares that are the busiest.
const BUSIEST: f64 = 0.05;

/// How wide a track is with the gap beside it, and on how many layers there can be one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tracks {
    pitch: Nm,
    layers: f64,
}

impl Tracks {
    pub fn on(board: &Board) -> Self {
        let layers = board.layers.iter();
        let signals = layers.filter(|l| matches!(l.kind, LayerKind::Copper(CopperUse::Signal | CopperUse::Mixed)));
        let class = board.classes.first();
        let usual = |of_class: Option<Nm>, of_board: Option<Nm>| of_class.or(of_board).unwrap_or(200_000);
        Self {
            pitch: usual(class.and_then(|c| c.track_width), board.limits.track_width)
                + usual(class.and_then(|c| c.clearance), board.limits.clearance),
            layers: signals.count().max(1) as f64,
        }
    }

    /// How wide a channel is for each track in it, when these are shared out among the layers.
    pub fn each(&self) -> f64 {
        self.pitch as f64 / self.layers
    }
}

pub(super) fn crowding(scene: &Scene, spots: &[Spot], lines: &[Line]) -> f64 {
    let Tracks { pitch, layers } = scene.tracks;
    let mut squares = Squares::over(scene.ground.bounds);
    for line in lines {
        let r = Rect::around([line.from, line.to]).grown(pitch / 2);
        let length = (line.from.x - line.to.x).abs() + (line.from.y - line.to.y).abs();
        squares.spread(&r, length as f64 * pitch as f64, |square, share| square.needed += share);
    }
    for (body, &spot) in spots.iter().enumerate() {
        for pad in scene.pose(body, spot).pads.iter().flatten() {
            let pad = moved(pad, spot.at);
            squares.spread(&pad, area(&pad), |square, share| square.taken += share);
        }
    }
    let whole = (SQUARE * SQUARE) as f64;
    // Even a square full of pads has some room between them.
    let share = |s: &Square| s.needed / (whole * layers - s.taken).max(whole * layers * 0.1);
    let mut busy: Vec<f64> = squares.all.iter().map(share).filter(|&share| share > 0.0).collect();
    busy.sort_by(|a, b| b.total_cmp(a));
    let few = (busy.len() as f64 * BUSIEST).ceil() as usize;
    busy.iter().take(few).sum::<f64>() / few.max(1) as f64
}

#[derive(Clone, Copy, Default)]
struct Square {
    needed: f64,
    taken: f64,
}

struct Squares {
    from: Point,
    across: Nm,
    down: Nm,
    all: Vec<Square>,
}

impl Squares {
    fn over(bounds: Rect) -> Self {
        // A damaged board may be of any size.
        let count = |size: Nm| (size / SQUARE + 1).clamp(1, 500);
        let size = if bounds.is_empty() {
            Point::ZERO
        } else {
            bounds.max - bounds.min
        };
        let (across, down) = (count(size.x), count(size.y));
        Self {
            from: if bounds.is_empty() { Point::ZERO } else { bounds.min },
            across,
            down,
            all: vec![Square::default(); (across * down) as usize],
        }
    }

    /// Shares an amount among the squares under a box.
    fn spread(&mut self, r: &Rect, amount: f64, add: impl Fn(&mut Square, f64)) {
        let place = |v: Nm, from: Nm, count: Nm| ((v - from).div_euclid(SQUARE)).clamp(0, count - 1);
        let all = area(r).max(1.0);
        for x in place(r.min.x, self.from.x, self.across)..=place(r.max.x, self.from.x, self.across) {
            for y in place(r.min.y, self.from.y, self.down)..=place(r.max.y, self.from.y, self.down) {
                let corner = self.from + Point::new(x * SQUARE, y * SQUARE);
                let shared = |low: Nm, high: Nm, at: Nm| (high.min(at + SQUARE) - low.max(at)).max(0) as f64;
                let part = shared(r.min.x, r.max.x, corner.x) * shared(r.min.y, r.max.y, corner.y);
                add(&mut self.all[(y * self.across + x) as usize], amount * part / all);
            }
        }
    }
}
