//! Pads that stand in a row: which way the row goes, and in what order they stand in it.

use ecad_model::Point;

use super::lanes::way as way_to;

/// Two that stand less than this apart along the row are in one place of it.
const LEAST_STEP: f64 = 1_000.0;
/// Pads are in one line when none is further off it than this.
const OFF_LINE: f64 = 2_000.0;

/// Places in a row, in its order.
#[derive(Clone, Debug)]
pub(super) struct Row {
    pub at: Vec<Point>,
    /// The way the row goes.
    pub way: (f64, f64),
    /// Between the first and the last.
    pub middle: Point,
    /// How far the pads reach out either side of the row, from the middle of each.
    pub reach: f64,
}

impl Row {
    /// The row that some places stand in, with the number of each in its order. The way is the one of eight that sets
    /// them furthest apart, or that of a line they are all on. `None` when two of them stand in one place of it.
    pub fn of(places: &[(Point, [f64; 2])]) -> Option<(Self, Vec<usize>)> {
        let slant = std::f64::consts::FRAC_1_SQRT_2;
        let mut ways = vec![(1.0, 0.0), (0.0, 1.0), (slant, slant), (slant, -slant)];
        ways.extend(line_through(places));
        let least = |way: &(f64, f64)| {
            let mut steps: Vec<f64> = places.iter().map(|(at, _)| along(*at, *way)).collect();
            steps.sort_by(f64::total_cmp);
            steps
                .windows(2)
                .map(|two| two[1] - two[0])
                .fold(f64::INFINITY, f64::min)
        };
        let best = ways.into_iter().map(|way| (least(&way), way));
        // Of two that are as good, the first.
        let (step, way) = best.reduce(|a, b| if b.0 > a.0 + 1.0 { b } else { a })?;
        if step < LEAST_STEP {
            return None;
        }
        let mut order: Vec<usize> = (0..places.len()).collect();
        order.sort_by(|&a, &b| along(places[a].0, way).total_cmp(&along(places[b].0, way)));
        let at = order.iter().map(|&n| places[n].0).collect();
        let reach = |half: [f64; 2]| (half[0] * way.1).abs() + (half[1] * way.0).abs();
        let reach = places.iter().map(|(_, half)| reach(*half)).fold(0.0, f64::max);
        Some((Self::new(at, way, reach), order))
    }

    pub fn new(at: Vec<Point>, way: (f64, f64), reach: f64) -> Self {
        let across = (-way.1, way.0);
        let between = |way| {
            let all = at.iter().map(|&at| along(at, way));
            let (low, high) = all.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
                (low.min(x), high.max(x))
            });
            (low + high) / 2.0
        };
        let (a, b) = (between(way), between(across));
        let middle = Point::new(
            (way.0 * a + across.0 * b).round() as i64,
            (way.1 * a + across.1 * b).round() as i64,
        );
        Self { at, way, middle, reach }
    }

    /// Square to the row, on the side of a place.
    pub fn out(&self, toward: Point) -> (f64, f64) {
        let out = (-self.way.1, self.way.0);
        let side = along(toward, out) - along(self.middle, out);
        if side < 0.0 { (-out.0, -out.1) } else { out }
    }
}

pub(super) fn along(at: Point, way: (f64, f64)) -> f64 {
    at.x as f64 * way.0 + at.y as f64 * way.1
}

/// The way of the line that all places are on.
fn line_through(places: &[(Point, [f64; 2])]) -> Option<(f64, f64)> {
    let first = places.first()?.0;
    let last = places
        .iter()
        .max_by(|a, b| a.0.distance(first).total_cmp(&b.0.distance(first)))?
        .0;
    if first == last {
        return None;
    }
    let way = way_to(first, last);
    let across = (-way.1, way.0);
    let is_on = |at: Point| (along(at, across) - along(first, across)).abs() <= OFF_LINE;
    places.iter().all(|(at, _)| is_on(*at)).then_some(way)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(places: &[(i64, i64)]) -> Option<(Row, Vec<usize>)> {
        let places: Vec<_> = places
            .iter()
            .map(|&(x, y)| (Point::new(x * 1000, y * 1000), [100_000.0, 300_000.0]))
            .collect();
        Row::of(&places)
    }

    #[test]
    fn pads_are_put_in_the_order_they_stand_in() {
        let (level, order) = row(&[(500, 0), (0, 0), (1000, 0)]).unwrap();
        assert_eq!((order, level.way, level.reach), (vec![1, 0, 2], (1.0, 0.0), 300_000.0));
        assert_eq!(level.middle, Point::new(500_000, 0));
        assert_eq!(level.out(Point::new(0, -9)), (0.0, -1.0));
        // In two rows that are half a step apart, each stands in a place of its own.
        let (staggered, order) = row(&[(0, 0), (500, 700), (1000, 0), (1500, 700)]).unwrap();
        assert_eq!((order, staggered.way), (vec![0, 1, 2, 3], (1.0, 0.0)));
        // Turned by 20 degrees, the row goes along its own line.
        let (turned, _) = row(&[(0, 0), (940, 342), (1880, 684)]).unwrap();
        assert!((turned.way.0 - 0.9397).abs() < 1e-3, "{:?}", turned.way);
    }

    #[test]
    fn pads_behind_each_other_are_no_row() {
        assert!(row(&[(0, 0), (1000, 0), (0, 1000), (1000, 1000)]).is_none());
    }
}
