//! Round pieces of the edge, which a way along the surface winds itself round.

use std::f64::consts::{PI, TAU};

use ecad_model::{Nm, Point, Sweep};
use ecad_rules::shape::Core;

/// A part of a circle, or all of it.
#[derive(Clone, Copy)]
pub(super) struct Round(pub Sweep);

impl Round {
    /// How far a direction is along it. Above its length when it does not pass there.
    fn along(&self, angle: f64) -> f64 {
        match self.0.by >= 0.0 {
            true => (angle - self.0.from).rem_euclid(TAU),
            false => (self.0.from - angle).rem_euclid(TAU),
        }
    }

    fn is_whole(&self) -> bool {
        self.0.by.abs() >= TAU
    }

    /// The place in a direction from its middle, if it passes there.
    pub fn at(&self, angle: f64) -> Option<Point> {
        (self.along(angle) <= self.0.by.abs()).then(|| self.place(angle, self.0.radius))
    }

    fn place(&self, angle: f64, away: f64) -> Point {
        let (x, y) = (self.0.cx + away * angle.cos(), self.0.cy + away * angle.sin());
        Point::new(x.round() as Nm, y.round() as Nm)
    }

    pub fn ends(&self) -> [Point; 2] {
        [self.0.from, self.0.from + self.0.by].map(|angle| self.place(angle, self.0.radius))
    }

    /// Where `p` is as seen from its middle: how far away, and in what direction.
    pub fn seen(&self, p: Point) -> (f64, f64) {
        let (dx, dy) = (p.x as f64 - self.0.cx, p.y as f64 - self.0.cy);
        (dx.hypot(dy), dy.atan2(dx))
    }

    /// The way along it between two places on it.
    pub fn walk(&self, a: Point, b: Point) -> f64 {
        let whole = self.0.by.abs();
        let along = |p| {
            let along = self.along(self.seen(p).1);
            // Rounding can put an end just before the start or just after the end.
            match along > whole {
                true if along - whole > TAU - along => 0.0,
                true => whole,
                false => along,
            }
        };
        let angle = f64::abs(along(a) - along(b));
        self.0.radius
            * match self.is_whole() {
                true => angle.min(TAU - angle),
                false => angle,
            }
    }

    /// The pieces between the places where other edges cross it.
    pub fn pieces<'e>(&self, edges: impl Iterator<Item = &'e Core>) -> Vec<Self> {
        let whole = self.0.by.abs();
        let crossed = edges.flat_map(|edge| self.crossed_by(edge)).flatten();
        let mut cuts: Vec<f64> = crossed
            .map(|angle| self.along(angle))
            .filter(|&along| along < whole)
            .collect();
        cuts.extend([0.0, whole]);
        cuts.sort_by(f64::total_cmp);
        let piece = |from: f64, to: f64| {
            let (from, by) = (self.0.from + from.copysign(self.0.by), (to - from).copysign(self.0.by));
            Self(Sweep { from, by, ..self.0 })
        };
        let long = cuts.windows(2).filter(|cut| cut[1] > cut[0]);
        long.map(|cut| piece(cut[0], cut[1])).collect()
    }

    /// The directions in which an edge crosses the circle, if it does.
    fn crossed_by(&self, edge: &Core) -> Option<[f64; 2]> {
        let Sweep { cx, cy, radius, .. } = self.0;
        // Both cross where a line at some distance from the middle does.
        let (distance, towards) = match edge {
            Core::Line(a, b) => {
                let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
                let distance = ((a.x as f64 - cx) * dy - (a.y as f64 - cy) * dx) / dx.hypot(dy);
                (distance, (-dx).atan2(dy))
            }
            Core::Arc(_, other) => {
                let (dx, dy) = (other.cx - cx, other.cy - cy);
                let apart = dx.hypot(dy);
                let distance = (apart * apart + radius * radius - other.radius * other.radius) / (2.0 * apart);
                (distance, dy.atan2(dx))
            }
            Core::Point(_) | Core::Area(_) => return None,
        };
        let turned = (distance / radius).acos();
        turned.is_finite().then_some([towards + turned, towards - turned])
    }

    /// Two places beside its middle, one on each side of the edge.
    pub fn beside(&self, by: f64) -> [Point; 2] {
        let angle = self.0.from + self.0.by / 2.0;
        [by, -by].map(|by| self.place(angle, self.0.radius + by))
    }

    /// Where the lines from `p` touch it.
    pub fn touched_from(&self, p: Point) -> impl Iterator<Item = Point> {
        let (distance, towards) = self.seen(p);
        let turned = (self.0.radius < distance).then(|| (self.0.radius / distance).acos());
        let angles = turned.map(|by| [towards + by, towards - by]);
        angles.into_iter().flatten().filter_map(|angle| self.at(angle))
    }

    /// The lines that touch both: those that pass on the same side of both, then those that cross over.
    pub fn touched_with(&self, other: &Self) -> impl Iterator<Item = (Point, Point)> {
        let (dx, dy) = (other.0.cx - self.0.cx, other.0.cy - self.0.cy);
        let (distance, towards) = (dx.hypot(dy), dy.atan2(dx));
        let lines = [(-other.0.radius, 0.0), (other.0.radius, PI)].map(|(radius, opposite)| {
            let cos = (self.0.radius + radius) / distance;
            let turned = (cos.abs() < 1.0).then(|| cos.acos());
            turned.map(|by| [towards + by, towards - by].map(|angle| (angle, angle + opposite)))
        });
        let angles = lines.into_iter().flatten().flatten();
        angles.filter_map(|(own, others)| Some((self.at(own)?, other.at(others)?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(cx: f64, from: f64, by: f64) -> Round {
        let (cy, radius) = (0.0, 1e6);
        Round(Sweep {
            cx,
            cy,
            radius,
            from,
            by,
        })
    }

    #[test]
    fn lines_touch_rounds_where_they_pass() {
        let whole = round(0.0, 0.0, TAU);
        let touched: Vec<_> = whole.touched_from(Point::new(2_000_000, 0)).collect();
        assert_eq!(touched, [Point::new(500_000, 866_025), Point::new(500_000, -866_025)]);
        assert_eq!(whole.touched_from(Point::new(500_000, 0)).count(), 0);
        let lower = round(0.0, 0.0, PI);
        assert_eq!(lower.touched_from(Point::new(2_000_000, 0)).count(), 1);

        let both: Vec<_> = whole.touched_with(&round(4e6, 0.0, TAU)).collect();
        assert_eq!(both.len(), 4);
        assert_eq!(both[0], (Point::new(0, 1_000_000), Point::new(4_000_000, 1_000_000)));
        assert_eq!(both[2], (Point::new(500_000, 866_025), Point::new(3_500_000, -866_025)));
    }

    #[test]
    fn other_edges_cut_it_into_pieces() {
        let whole = round(0.0, 0.0, TAU);
        let at = |x, y| Point::new(x, y);
        let turns = |edge: Core| -> Vec<f64> {
            let pieces = whole.pieces([edge].iter());
            pieces
                .iter()
                .map(|piece| (piece.0.by / PI * 2.0 * 1e6).round() / 1e6)
                .collect()
        };
        assert_eq!(turns(Core::Line(at(0, -2_000_000), at(0, 2_000_000))), [1.0, 2.0, 1.0]);
        assert_eq!(turns(Core::Line(at(3_000_000, -1), at(3_000_000, 1))), [4.0]);
        let (start, mid) = (at(2_414_214, 0), at(-414_214, 0));
        let circle = ecad_model::Arc3 { start, mid, end: start };
        let sweep = circle.sweep().unwrap();
        assert_eq!(
            whole
                .crossed_by(&Core::Arc(circle, sweep))
                .map(|[a, b]| (a - b).round()),
            Some(3.0)
        );
    }

    #[test]
    fn walks_go_the_short_way_round_a_circle_and_along_an_arc() {
        let (right, down, up) = (
            Point::new(1_000_000, 0),
            Point::new(0, 1_000_000),
            Point::new(0, -1_000_000),
        );
        let is = |found: f64, quarters: f64| assert!((found - quarters * PI / 2.0 * 1e6).abs() < 10.0, "{found}");
        is(round(0.0, 0.0, TAU).walk(right, up), 1.0);
        // From below over the left to above, so the right is not on it.
        is(round(0.0, PI / 2.0, PI).walk(down, up), 2.0);
        // An end that rounding has put a little before the start.
        is(round(0.0, 0.0, PI / 2.0).walk(Point::new(1_000_000, -1), down), 1.0);
    }
}
