//! Leaves out corners that are not needed.

use ecad_model::Point;

use crate::room::Room;
use crate::search::Cost;
use crate::shape::{Heading, Path, Way};

/// How many legs one plain way may take the place of.
const MOST_LEGS: usize = 12;

/// How often a part is replaced at most. Every time leaves the path better than it was.
const MOST_TIMES: usize = 200;

/// Replaces parts of a path by plain ways as long as that makes it better.
pub(super) fn tighten(room: &mut Room, path: Path, before: Option<Heading>, cost: &Cost) -> Path {
    let mut points = path.points().to_vec();
    let (mut from, mut times) = (0, 0);
    while from + 2 < points.len() {
        match better(room, &points, from, before, cost) {
            Some((to, way)) if times < MOST_TIMES => {
                points.splice(from + 1..to, way.corner);
                points = Path::through(points).points().to_vec();
                // The corners before it may be needless now.
                from = from.saturating_sub(MOST_LEGS);
                times += 1;
            }
            _ => from += 1,
        }
    }
    Path::through(points)
}

/// The plain way from one corner to a later one that saves the most.
fn better(
    room: &mut Room,
    points: &[Point],
    from: usize,
    before: Option<Heading>,
    cost: &Cost,
) -> Option<(usize, Way)> {
    let last = points.len() - 1;
    let before = from
        .checked_sub(1)
        .map_or(before, |n| Some(Heading::of(points[n], points[from])));
    let mut best = None;
    // A saving of less than a micrometre is only rounding.
    let mut most = 1000.0;
    for to in (from + 2)..=(from + MOST_LEGS).min(last) {
        let after = points.get(to + 1).copied();
        let price = |part: &mut dyn Iterator<Item = Point>| {
            let part: Vec<Point> = part.chain(after).collect();
            price(&part, before, cost, from == 0, after.is_none_or(|_| to + 1 == last))
        };
        let own = price(&mut points[from..=to].iter().copied());
        for way in cost.corners.ways(points[from], points[to]).into_iter().flatten() {
            let new = [Some(way.from), way.corner, Some(way.to)];
            let saved = own - price(&mut new.into_iter().flatten());
            if saved > most && way.legs().all(|(a, b)| room.is_clear(a, b)) {
                (most, best) = (saved, Some((to, way)));
            }
        }
    }
    best
}

/// What a part of a path costs.
pub(crate) fn price(part: &[Point], before: Option<Heading>, cost: &Cost, is_first: bool, is_last: bool) -> f64 {
    let last = part.len().saturating_sub(2);
    let mut heading = before;
    let mut sum = 0.0;
    for (n, leg) in part.windows(2).enumerate() {
        let way = Way {
            from: leg[0],
            corner: None,
            to: leg[1],
        };
        sum += cost.of(way, heading, is_first && n == 0, is_last && n == last);
        if let Some((_, new)) = way.headings() {
            // Only a way with a corner has a choice.
            if is_first && n == 0 && !(is_last && last == 0) {
                sum += cost.of_posture(new);
            }
            heading = Some(new);
        }
    }
    sum
}
