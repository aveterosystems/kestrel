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
pub(crate) fn snapped(p: Point, grid: i64) -> Point {
    let near = |v: i64| (v + grid / 2).div_euclid(grid.max(1)) * grid;
    Point::new(near(p.x), near(p.y))
}

/// How far a place is from a straight line between two others.
pub(crate) fn distance(at: Point, a: Point, b: Point) -> f64 {
    let (along, to) = (b - a, at - a);
    let ([u, v], [x, y]) = ([along.x as f64, along.y as f64], [to.x as f64, to.y as f64]);
    let share = ((x * u + y * v) / (u * u + v * v).max(1.)).clamp(0., 1.);
    (x - u * share).hypot(y - v * share)
}

/// Whether a place is within reach of the outline of an area.
pub(super) fn is_on_edge(outline: &[Vec<Point>], at: Point, near: f64) -> bool {
    outline.iter().any(|ring| {
        let ends = ring.iter().zip(ring.iter().cycle().skip(1));
        ends.into_iter().any(|(&a, &b)| distance(at, a, b) <= near)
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
