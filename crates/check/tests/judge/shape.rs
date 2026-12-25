//! Shapes as lines with a width and areas with a rim, and how far two are apart, by trying every line of one
//! against every line of the other.
//!
//! None of this comes from the crates that are judged. Curves are lines here, at most [`COARSE`] off.

/// Nanometres from the board's origin.
pub type Spot = (f64, f64);

/// How far a line may run beside the curve it stands for, in nanometres.
pub const COARSE: f64 = 20.0;

/// The gap between things that lie over each other, whatever their width.
const CROSSED: f64 = -1000.0;

#[derive(Clone, Debug)]
pub struct Blob {
    /// Lines from each to the next.
    pub path: Vec<Spot>,
    /// Whether the path goes round an area, all of which counts.
    pub is_area: bool,
    /// How far it reaches beyond the path.
    pub radius: f64,
}

impl Blob {
    pub fn disc(at: Spot, radius: f64) -> Self {
        Self::stroke(vec![at, at], radius)
    }

    pub fn stroke(path: Vec<Spot>, radius: f64) -> Self {
        Self {
            path,
            is_area: false,
            radius,
        }
    }

    pub fn area(mut path: Vec<Spot>, radius: f64) -> Self {
        path.extend(path.first().copied());
        Self {
            path,
            is_area: true,
            radius,
        }
    }

    /// Left, top, right and bottom.
    pub fn bounds(&self) -> [f64; 4] {
        let start = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        let [a, b, c, d] = self
            .path
            .iter()
            .fold(start, |[a, b, c, d], &(x, y)| [a.min(x), b.min(y), c.max(x), d.max(y)]);
        [a - self.radius, b - self.radius, c + self.radius, d + self.radius]
    }

    fn holds(&self, (x, y): Spot) -> bool {
        let crosses = |&[a, b]: &[Spot; 2]| (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0;
        self.is_area && self.path.array_windows().filter(|line| crosses(line)).count() % 2 == 1
    }

    /// The lines that come within `reach` of a box.
    fn lines_near(&self, [left, top, right, bottom]: [f64; 4], reach: f64) -> Vec<[Spot; 2]> {
        let is_near = |&&[a, b]: &&[Spot; 2]| {
            a.0.max(b.0) >= left - reach
                && a.0.min(b.0) <= right + reach
                && a.1.max(b.1) >= top - reach
                && a.1.min(b.1) <= bottom + reach
        };
        self.path.array_windows().filter(is_near).copied().collect()
    }

    /// How far apart the copper of the two is, or just some length of `limit` or more. Zero when they touch,
    /// and less when one runs into the other.
    pub fn gap(&self, other: &Self, limit: f64) -> f64 {
        let reach = limit + self.radius + other.radius;
        let own = self.lines_near(other.bounds(), reach);
        let others = other.lines_near(self.bounds(), reach);
        let between = own.iter().flat_map(|a| others.iter().map(move |b| line_to_line(a, b)));
        let nearest = between.fold(f64::MAX, f64::min);
        // Only things that do not cross can lie wholly within each other.
        let is_within = nearest != CROSSED && (self.holds(other.path[0]) || other.holds(self.path[0]));
        let nearest = if is_within { CROSSED } else { nearest };
        nearest - self.radius - other.radius
    }
}

fn line_to_line(&[a, b]: &[Spot; 2], &[c, d]: &[Spot; 2]) -> f64 {
    let side = |p: Spot, q: Spot, r: Spot| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    let cross = |p, q, r, s| side(p, q, r) * side(p, q, s) < 0.0;
    if cross(a, b, c, d) && cross(c, d, a, b) {
        return CROSSED;
    }
    let ends = [
        spot_to_line(a, c, d),
        spot_to_line(b, c, d),
        spot_to_line(c, a, b),
        spot_to_line(d, a, b),
    ];
    ends.into_iter().fold(f64::MAX, f64::min)
}

fn spot_to_line(p: Spot, a: Spot, b: Spot) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let along = match length > 0.0 {
        true => (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length).clamp(0.0, 1.0),
        false => 0.0,
    };
    (a.0 + along * dx - p.0).hypot(a.1 + along * dy - p.1)
}

/// The curve through three spots, from the first to the last. When these two are one it is a whole circle.
pub fn arc(from: Spot, through: Spot, to: Spot) -> Vec<Spot> {
    if from == to {
        let centre = ((from.0 + through.0) / 2.0, (from.1 + through.1) / 2.0);
        let radius = (from.0 - centre.0).hypot(from.1 - centre.1);
        return curve(centre, radius, 0.0, std::f64::consts::TAU);
    }
    // The centre is as far from all three.
    let (bx, by, cx, cy) = (through.0 - from.0, through.1 - from.1, to.0 - from.0, to.1 - from.1);
    let twice = 2.0 * (bx * cy - by * cx);
    if twice.abs() < 1e-6 * (bx.hypot(by) * cx.hypot(cy)).max(1.0) {
        return vec![from, to];
    }
    let (b2, c2) = (bx * bx + by * by, cx * cx + cy * cy);
    let centre = (
        from.0 + (cy * b2 - by * c2) / twice,
        from.1 + (bx * c2 - cx * b2) / twice,
    );
    let angle = |p: Spot| (p.1 - centre.1).atan2(p.0 - centre.0);
    let turn = std::f64::consts::TAU;
    let (start, middle) = (angle(from), (angle(through) - angle(from)).rem_euclid(turn));
    let end = (angle(to) - start).rem_euclid(turn);
    let by = if middle <= end { end } else { end - turn };
    let mut path = curve(centre, (from.0 - centre.0).hypot(from.1 - centre.1), start, by);
    // The very ends, whatever the sums above made of them.
    path[0] = from;
    path.pop();
    path.push(to);
    path
}

/// A part of a circle, from one angle on by another.
pub fn curve(centre: Spot, radius: f64, from: f64, by: f64) -> Vec<Spot> {
    let step = 2.0 * (1.0 - COARSE / radius.max(2.0 * COARSE)).acos();
    let steps = (by.abs() / step).ceil().max(1.0);
    let at = |n: f64| (from + by * n / steps).sin_cos();
    let spot = |(sin, cos): (f64, f64)| (centre.0 + radius * cos, centre.1 + radius * sin);
    (0..=steps as usize).map(|n| spot(at(n as f64))).collect()
}
