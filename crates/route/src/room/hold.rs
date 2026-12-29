//! What a track lies against: the thing that keeps it from going nearer to where it is wanted.

use ecad_model::{Nm, Point, Rect, Track};
use ecad_rules::shape::{self, Near, Outline};

use super::Kept;

/// A track that could go nearer to a thing by less than this lies against it.
const AGAINST: Nm = 50_000;
/// Whole nanometres cannot say exactly where a slanted track is, so a gap may lack this much.
const ROUNDING: Nm = 2;

/// The gap between a track and what it lies against.
#[derive(Clone, Debug)]
pub struct Hold<'a> {
    pub kept: &'a Kept,
    /// From the edge of the track to that of the thing.
    pub from: Point,
    pub to: Point,
    pub found: Nm,
}

impl Hold<'_> {
    /// Whether the track is closer than it may be.
    pub fn is_too_close(&self) -> bool {
        self.found + ROUNDING < self.kept.gap
    }
}

/// What holds the tracks, of everything that they are kept clear of. Of several things it is the one that they are too
/// close to, or else the one that they touch nearest to `end`. What gets pushed aside holds nothing.
pub fn held_by<'a>(kept: &'a [Kept], tracks: &[Track], end: Point) -> Option<Hold<'a>> {
    let outlines: Vec<(Outline, Nm)> = tracks.iter().map(|t| (shape::track(t), t.width / 2)).collect();
    let all = outlines.iter().map(|(track, _)| track.bounds).reduce(Rect::union)?;
    // Most of a board is nowhere near.
    let is_near = |kept: &&Kept| all.grown(kept.gap + AGAINST).intersects(&kept.outline.bounds);
    let near = kept.iter().filter(|kept| kept.item.is_some()).filter(is_near);
    let holds = near.flat_map(|kept| {
        let holds = outlines.iter().filter_map(move |(track, half)| {
            let near = track.nearest(&kept.outline, (kept.gap + AGAINST) as f64)?;
            Some(hold(kept, near, *half))
        });
        holds.collect::<Vec<_>>()
    });
    let far = |hold: &Hold| (!hold.is_too_close(), hold.from.distance(end));
    holds.min_by(|a, b| far(a).partial_cmp(&far(b)).unwrap_or(std::cmp::Ordering::Equal))
}

/// `near` goes from the middle of the track, which is `half` from its edge.
fn hold(kept: &Kept, near: Near, half: Nm) -> Hold<'_> {
    let long = near.from.distance(near.to);
    let along = |far: f64| {
        let share = if long > 0.0 { far / long } else { 0.0 };
        let go = |a: Nm, b: Nm| a + ((b - a) as f64 * share).round() as Nm;
        Point::new(go(near.from.x, near.to.x), go(near.from.y, near.to.y))
    };
    Hold {
        kept,
        from: along(half as f64),
        to: along(half as f64 + near.distance),
        found: near.distance.round() as Nm,
    }
}
