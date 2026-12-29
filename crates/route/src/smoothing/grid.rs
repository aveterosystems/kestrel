//! Puts legs back on the router's grid that moving them has taken off it. The first and the last leg of a stretch are on
//! the lines of what they lead to, such as the middle of a pad.

use ecad_model::{Nm, Point};

use crate::room::Room;
use crate::shape::Path;
use crate::tidy::shifted;

/// The finest step of the router.
const STEP: Nm = 50_000;

/// The path with its legs moved to the nearest line of the grid, where there is room. Those that lie as they did before
/// stay, as a board can have been drawn on another grid.
pub(super) fn onto_grid(room: &mut Room, path: Path, before: &Path) -> Path {
    let mut points = path.points().to_vec();
    for n in 1..points.len().saturating_sub(2) {
        let four = [points[n - 1], points[n], points[n + 1], points[n + 2]];
        let Some((line, across)) = line(four[1], four[2]) else {
            continue;
        };
        let is_as_before = before.legs().any(|(a, b)| self::line(a, b) == Some((line, across)));
        let off = (line + STEP / 2).rem_euclid(STEP) - STEP / 2;
        if off == 0 || is_as_before {
            continue;
        }
        let by = off.abs() as f64
            / if across.0 == 0 || across.1 == 0 {
                1.0
            } else {
                2f64.sqrt()
            };
        let moved = [by, -by].into_iter().filter_map(|by| shifted(four, by));
        let is_on = |(a, b): &(Point, Point)| self::line(*a, *b).is_some_and(|(line, _)| line % STEP == 0);
        let is_clear = |&(a, b): &(Point, Point)| {
            [(four[0], a), (a, b), (b, four[3])].map(|(a, b)| room.is_clear(a, b)) == [true; 3]
        };
        if let Some((a, b)) = moved.filter(is_on).find(is_clear) {
            (points[n], points[n + 1]) = (a, b);
        }
    }
    Path::through(points)
}

/// Which level, upright or slanted line a leg is on: the figures that `x` and `y` are taken times, and what that comes to
/// everywhere on it. `None` for any other leg.
fn line(a: Point, b: Point) -> Option<(Nm, (Nm, Nm))> {
    let d = b - a;
    let across = match (d.x, d.y) {
        (0, 0) => return None,
        (0, _) => (1, 0),
        (_, 0) => (0, 1),
        (x, y) if x == y => (1, -1),
        (x, y) if x == -y => (1, 1),
        _ => return None,
    };
    Some((a.x * across.0 + a.y * across.1, across))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_which_line_a_leg_is_on() {
        let p = |x, y| Point::new(x, y);
        assert_eq!(line(p(0, 7), p(5, 7)), Some((7, (0, 1))));
        assert_eq!(line(p(3, 7), p(5, 9)), line(p(0, 4), p(1, 5)));
        assert_eq!(line(p(3, 7), p(5, 5)), Some((10, (1, 1))));
        assert_eq!(line(p(3, 7), p(5, 8)), None);
    }
}
