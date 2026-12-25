//! The way from the last corner of an outline to the pointer.
//!
//! The corners at 45° follow KiCad's `DIRECTION_45::BuildInitialTrace` in `common/geometry/direction_45.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Arc3, Point};

/// How the way to the next corner goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bend {
    /// Straight, then at 45°, or the other way round.
    #[default]
    FortyFive,
    /// Level or upright, with one corner between.
    Ninety,
    /// Straight to the pointer.
    Free,
    /// An arc that goes on from the last piece without a corner.
    Arc,
}

/// The corners on the way from one place to another, both included. `turned` puts the corner on the other side.
pub(crate) fn corners(from: Point, to: Point, bend: Bend, turned: bool) -> Vec<Point> {
    let way = to - from;
    let (dx, dy) = (way.x.abs(), way.y.abs());
    let corner = match bend {
        _ if dx == 0 || dy == 0 => None,
        Bend::Free | Bend::Arc => None,
        Bend::Ninety => Some(match (dx >= dy) != turned {
            true => Point::new(to.x, from.y),
            false => Point::new(from.x, to.y),
        }),
        Bend::FortyFive if dx == dy => None,
        Bend::FortyFive => {
            let short = dx.min(dy);
            let diagonal = Point::new(short * way.x.signum(), short * way.y.signum());
            Some(if turned { from + diagonal } else { to - diagonal })
        }
    };
    [Some(from), corner, Some(to)].into_iter().flatten().collect()
}

/// The arc from a place, setting off along `towards`, to another place. `None` when the other place is straight
/// ahead or behind, where the way is a line.
pub(crate) fn arc(from: Point, towards: [f64; 2], to: Point) -> Option<Arc3> {
    let [tx, ty] = unit(towards)?;
    let (dx, dy) = ((to.x - from.x) as f64, (to.y - from.y) as f64);
    // The centre is on the normal at the start, as far from the start as from the end.
    let (nx, ny) = (-ty, tx);
    let across = dx * nx + dy * ny;
    if across.abs() < 1.0 {
        return None;
    }
    let s = (dx * dx + dy * dy) / (2.0 * across);
    let (cx, cy) = (from.x as f64 + s * nx, from.y as f64 + s * ny);
    let r = s.abs();
    let start = (from.y as f64 - cy).atan2(from.x as f64 - cx);
    let end = (to.y as f64 - cy).atan2(to.x as f64 - cx);
    // Which way round it goes is the way the start sets off.
    let turn = if s > 0.0 { 1.0 } else { -1.0 };
    let by = ((end - start) * turn).rem_euclid(std::f64::consts::TAU) * turn;
    let half = start + by / 2.0;
    let mid = Point::new(
        (cx + r * half.cos()).round() as i64,
        (cy + r * half.sin()).round() as i64,
    );
    Some(Arc3 {
        start: from,
        mid,
        end: to,
    })
}

/// Which way an arc goes on at its end.
pub(crate) fn arc_end_way(arc: &Arc3) -> Option<[f64; 2]> {
    let sweep = arc.sweep()?;
    let at = sweep.from + sweep.by;
    let turn = sweep.by.signum();
    Some([-at.sin() * turn, at.cos() * turn])
}

fn unit([x, y]: [f64; 2]) -> Option<[f64; 2]> {
    let long = x.hypot(y);
    (long > 0.0).then(|| [x / long, y / long])
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn p(x: i64, y: i64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn corners_at_45_go_straight_first_unless_turned() {
        assert_eq!(
            corners(p(0, 0), p(10, 4), Bend::FortyFive, false),
            [p(0, 0), p(6, 0), p(10, 4)]
        );
        assert_eq!(
            corners(p(0, 0), p(10, 4), Bend::FortyFive, true),
            [p(0, 0), p(4, 4), p(10, 4)]
        );
        assert_eq!(
            corners(p(0, 0), p(-3, -9), Bend::FortyFive, false),
            [p(0, 0), p(0, -6), p(-3, -9)]
        );
        assert_eq!(corners(p(0, 0), p(5, 5), Bend::FortyFive, false), [p(0, 0), p(5, 5)]);
    }

    #[test]
    fn corners_at_90_go_the_longer_way_first_unless_turned() {
        assert_eq!(
            corners(p(0, 0), p(10, 4), Bend::Ninety, false),
            [p(0, 0), p(10, 0), p(10, 4)]
        );
        assert_eq!(
            corners(p(0, 0), p(10, 4), Bend::Ninety, true),
            [p(0, 0), p(0, 4), p(10, 4)]
        );
        assert_eq!(corners(p(0, 0), p(0, 4), Bend::Ninety, false), [p(0, 0), p(0, 4)]);
        assert_eq!(corners(p(0, 0), p(3, 4), Bend::Free, false), [p(0, 0), p(3, 4)]);
    }

    #[test]
    fn an_arc_sets_off_the_way_it_is_told() {
        // Setting off along x to a place straight below at twice the radius makes a half circle.
        let half = arc(p(0, 0), [1.0, 0.0], p(0, 2000)).unwrap();
        assert_eq!(half.mid, p(1000, 1000));
        // A quarter, ending going down.
        let quarter = arc(p(0, 0), [1.0, 0.0], p(1000, 1000)).unwrap();
        let s = std::f64::consts::FRAC_1_SQRT_2;
        assert!(
            quarter
                .mid
                .distance(p((1000.0 * s) as i64, (1000.0 - 1000.0 * s) as i64))
                < 2.0
        );
        let [x, y] = arc_end_way(&quarter).unwrap();
        assert!(x.abs() < 1e-3 && (y - 1.0).abs() < 1e-3);
        // Behind the start it goes the long way round, on the side the end is on.
        let long = arc(p(0, 0), [1.0, 0.0], p(-1000, -1000)).unwrap();
        assert!(long.mid.x > 0 && long.mid.y < -1000);
        assert_eq!(arc(p(0, 0), [1.0, 0.0], p(5000, 0)), None);
    }
}
