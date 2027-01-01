//! Parts of one kind beside each other that just miss one line. Further apart they are meant to stand where they do.

use ecad_model::{Board, Footprint, MM, Nm, Point};
use ecad_rules::shape::pad_centre;

use super::{Fault, Unfinished};

/// From here on it can be seen, and up to there it looks like a mistake.
const SEEN: std::ops::Range<Nm> = MM / 12..MM * 4 / 10;

pub(super) fn find(board: &Board, is_placed: &impl Fn(usize) -> bool) -> Vec<Unfinished> {
    let small: Vec<(usize, &Footprint, Point, f64)> = board
        .footprints
        .iter()
        .enumerate()
        .filter(|(n, _)| is_placed(*n))
        .filter_map(|(n, part)| {
            let [a, b] = &part.pads[..] else { return None };
            let [from, to] = [a, b].map(|pad| pad_centre(pad, &part.place));
            let middle = Point::new(i64::midpoint(from.x, to.x), i64::midpoint(from.y, to.y));
            Some((n, &**part, middle, from.distance(to)))
        })
        .collect();
    let mut found = Vec::new();
    for (i, &(a, part, at, long)) in small.iter().enumerate() {
        for &(b, other, its, _) in &small[i + 1..] {
            let is_alike = part.library == other.library
                && part.side == other.side
                && (part.place.angle - other.place.angle).rem_euclid(180.0) < 0.1;
            if !is_alike || at.distance(its) > 2.5 * long {
                continue;
            }
            let by = (at.x - its.x).abs().min((at.y - its.y).abs());
            if SEEN.contains(&by) {
                found.push(Unfinished {
                    what: Fault::OutOfLine { parts: [a, b], by },
                    at,
                });
            }
        }
    }
    found.sort_by_key(|one| match one.what {
        Fault::OutOfLine { by, .. } => -by,
        _ => 0,
    });
    found
}
