//! Places joined by straight legs.

use ecad_model::{Nm, Point};

use super::{Heading, Way};

/// A path has no legs without a length and no corners that are none.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Path(Vec<Point>);

impl Path {
    /// One place, which goes nowhere yet.
    pub fn at(start: Point) -> Self {
        Self(vec![start])
    }

    pub fn through(points: impl IntoIterator<Item = Point>) -> Self {
        let mut path = Self::default();
        points.into_iter().for_each(|p| path.go_to(p));
        path
    }

    pub fn along(way: Way) -> Self {
        Self::through([Some(way.from), way.corner, Some(way.to)].into_iter().flatten())
    }

    /// Goes straight on to `p`.
    pub fn go_to(&mut self, p: Point) {
        if let [.., a, b] = self.0[..]
            && is_between(b, a, p)
        {
            self.0.pop();
        }
        if self.0.last() != Some(&p) {
            self.0.push(p);
        }
    }

    pub fn points(&self) -> &[Point] {
        &self.0
    }

    pub fn start(&self) -> Option<Point> {
        self.0.first().copied()
    }

    pub fn end(&self) -> Option<Point> {
        self.0.last().copied()
    }

    /// Whether it goes nowhere.
    pub fn is_empty(&self) -> bool {
        self.0.len() < 2
    }

    pub fn legs(&self) -> impl DoubleEndedIterator<Item = (Point, Point)> + '_ {
        self.0.windows(2).map(|w| (w[0], w[1]))
    }

    pub fn length(&self) -> f64 {
        self.legs().map(|(a, b)| a.distance(b)).sum()
    }

    pub fn last_heading(&self) -> Option<Heading> {
        self.legs().next_back().map(|(a, b)| Heading::of(a, b))
    }

    /// How many corners turn by more than a square one.
    pub fn sharp_corners(&self) -> usize {
        let headings: Vec<Heading> = self.legs().map(|(a, b)| Heading::of(a, b)).collect();
        headings.windows(2).filter(|pair| pair[0].turn(pair[1]) > 91.0).count()
    }

    /// Cuts out every loop, so that the path never crosses itself.
    pub fn without_loops(self) -> Self {
        let mut path = Self::default();
        for p in self.0 {
            let Some(from) = path.end() else {
                path.go_to(p);
                continue;
            };
            let crossed = path.legs().enumerate().find_map(|(n, leg)| {
                let is_joined = n + 2 == path.0.len();
                let at = meeting(leg, (from, p))?;
                (!is_joined || at != from).then_some((n, at))
            });
            if let Some((n, at)) = crossed {
                path.0.truncate(n + 1);
                path.go_to(at);
            }
            path.go_to(p);
        }
        path
    }
}

/// Whether `p` is on the straight line from `a` to `b`.
fn is_between(p: Point, a: Point, b: Point) -> bool {
    let (d, v) = (p - a, b - p);
    let cross = d.x as i128 * v.y as i128 - d.y as i128 * v.x as i128;
    cross == 0 && d.x as i128 * v.x as i128 + d.y as i128 * v.y as i128 >= 0
}

/// The place on the leg from `a` to `b` that is nearest to `p`.
pub(crate) fn on_leg(p: Point, a: Point, b: Point) -> Point {
    let (d, v) = (b - a, p - a);
    if d == Point::ZERO {
        return a;
    }
    let (dx, dy) = (d.x as f64, d.y as f64);
    let along = ((v.x as f64 * dx + v.y as f64 * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    if d.x.abs() == d.y.abs() {
        // Exactly on the slant, which rounding both axes alone would not give.
        let step = (along * dx.abs()).round() as Nm;
        return a + Point::new(d.x.signum() * step, d.y.signum() * step);
    }
    a + Point::new((along * dx).round() as Nm, (along * dy).round() as Nm)
}

/// Where two legs meet or cross.
fn meeting(a: (Point, Point), b: (Point, Point)) -> Option<Point> {
    if let Some(at) = ecad_rules::shape::crossing(a, b) {
        return Some(at);
    }
    let touches = |p: Point, leg: (Point, Point)| is_between(p, leg.0, leg.1);
    let ends = [(b.1, a), (a.0, b), (a.1, b), (b.0, a)];
    ends.into_iter().find(|&(p, leg)| touches(p, leg)).map(|(p, _)| p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: Nm, y: Nm) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn straight_corners_and_empty_legs_vanish() {
        let path = Path::through([p(0, 0), p(0, 0), p(5, 0), p(9, 0), p(9, 4), p(9, 4), p(9, 9)]);
        assert_eq!(path.points(), [p(0, 0), p(9, 0), p(9, 9)]);
        // Back over itself is a corner.
        assert_eq!(Path::through([p(0, 0), p(9, 0), p(5, 0)]).points().len(), 3);
    }

    #[test]
    fn loops_are_cut_out() {
        let ways = [p(0, 0), p(100, 0), p(100, 50), p(50, 50), p(50, -50)];
        let path = Path::through(ways).without_loops();
        assert_eq!(path.points(), [p(0, 0), p(50, 0), p(50, -50)]);
        let back = Path::through([p(0, 0), p(100, 0), p(40, 0), p(40, 70)]).without_loops();
        assert_eq!(back.points(), [p(0, 0), p(40, 0), p(40, 70)]);
        let plain = Path::through([p(0, 0), p(100, 0), p(150, 50)]);
        assert_eq!(plain.clone().without_loops(), plain);
    }

    #[test]
    fn the_nearest_place_on_a_slant_is_on_it() {
        let at = on_leg(p(7, 2), p(0, 0), p(100, 100));
        assert_eq!(at.x, at.y);
        assert_eq!(on_leg(p(-5, 3), p(0, 0), p(100, 0)), p(0, 0));
    }
}
