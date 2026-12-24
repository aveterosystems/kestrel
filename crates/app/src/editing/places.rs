//! Where things may go while they are carried: on the grid, along one way, and by which edge an area is held.

use ecad_edit::Axis;
use ecad_model::Point;

/// The way something has gone the furthest.
pub(super) fn way(by: Point) -> Option<Axis> {
    (by != Point::ZERO).then(|| if by.x.abs() >= by.y.abs() { Axis::X } else { Axis::Y })
}

/// The part of a move that goes one way.
pub(super) fn kept(along: Option<Axis>, by: Point) -> Point {
    match along {
        Some(Axis::X) => Point::new(by.x, 0),
        Some(Axis::Y) => Point::new(0, by.y),
        None => by,
    }
}

/// The nearest point of the grid, which starts at the corner of the page.
pub(super) fn snapped(p: Point, grid: i64) -> Point {
    let near = |v: i64| (v + grid / 2).div_euclid(grid.max(1)) * grid;
    Point::new(near(p.x), near(p.y))
}

/// Whether a place is within reach of the outline of an area.
pub(super) fn is_on_edge(outline: &[Vec<Point>], at: Point, near: f64) -> bool {
    outline.iter().any(|ring| {
        let ends = ring.iter().zip(ring.iter().cycle().skip(1));
        ends.into_iter().any(|(&a, &b)| {
            let (along, to) = (b - a, at - a);
            let long = (along.x as f64).powi(2) + (along.y as f64).powi(2);
            let share = (to.x as f64 * along.x as f64 + to.y as f64 * along.y as f64) / long.max(1.);
            let share = share.clamp(0., 1.);
            let off = [
                to.x as f64 - along.x as f64 * share,
                to.y as f64 - along.y as f64 * share,
            ];
            off[0].hypot(off[1]) <= near
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_go_to_the_nearest_point_of_the_grid() {
        let at = |x, y| snapped(Point::new(x, y), 100);
        assert_eq!(at(149, 151), Point::new(100, 200));
        assert_eq!(at(-149, -151), Point::new(-100, -200));
        assert_eq!(at(0, -30), Point::ZERO);
    }

    #[test]
    fn an_area_is_held_by_its_edge() {
        let ring = [(0, 0), (1000, 0), (1000, 1000), (0, 1000)].map(|(x, y)| Point::new(x, y));
        let on = |x, y| is_on_edge(&[ring.to_vec()], Point::new(x, y), 20.);
        assert!(on(500, 15) && on(-10, 500) && on(5, 990));
        assert!(!on(500, 500) && !on(500, -30) && !on(1100, 0));
    }
}
