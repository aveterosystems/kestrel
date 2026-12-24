//! Polygons that can be asked quickly what is inside them and what is near their sides.

use ecad_model::{Nm, Point, Rect};

/// How many boxes go into one box of the level above.
const GROUP: usize = 8;

/// A side of a ring.
pub type Side = (Point, Point);

/// Closed rings, where a place is inside if it is within an odd number of them.
///
/// Neighbouring sides are near each other, so boxes round runs of sides, and boxes round runs of
/// those, make a good tree without any sorting.
#[derive(Clone, Debug)]
pub struct Area {
    rings: Vec<Vec<Point>>,
    sides: Vec<Side>,
    /// Boxes round each run of `GROUP` sides, then round each run of `GROUP` boxes, up to one.
    levels: Vec<Vec<Rect>>,
}

impl Area {
    pub fn new(rings: Vec<Vec<Point>>) -> Self {
        let sides: Vec<Side> = rings
            .iter()
            .flat_map(|ring| {
                let next = ring.iter().cycle().skip(1);
                ring.iter().copied().zip(next.copied())
            })
            .collect();
        let mut levels = vec![boxes(&sides, |s| Rect::around([s.0, s.1]))];
        while let Some(last) = levels.last().filter(|l| l.len() > 1) {
            levels.push(boxes(last, |r| *r));
        }
        Self { rings, sides, levels }
    }

    pub fn rings(&self) -> &[Vec<Point>] {
        &self.rings
    }

    pub fn bounds(&self) -> Rect {
        let top = self.levels.last().and_then(|l| l.first());
        top.copied().unwrap_or(Rect::EMPTY)
    }

    pub fn contains(&self, p: Point) -> bool {
        let mut inside = false;
        let reaches = |r: &Rect| r.min.y <= p.y && p.y < r.max.y && p.x <= r.max.x;
        self.visit(reaches, |_, &(a, b)| inside ^= crosses_ray(p, a, b));
        inside
    }

    /// Calls `each` with the sides, and their places in the list, of runs whose box `wanted` accepts.
    pub fn visit(&self, mut wanted: impl FnMut(&Rect) -> bool, mut each: impl FnMut(usize, &Side)) {
        self.descend(self.levels.len() - 1, 0, &mut wanted, &mut each);
    }

    fn descend(
        &self,
        level: usize,
        at: usize,
        wanted: &mut impl FnMut(&Rect) -> bool,
        each: &mut impl FnMut(usize, &Side),
    ) {
        let Some(bounds) = self.levels[level].get(at) else {
            return;
        };
        if !wanted(bounds) {
            return;
        }
        let first = at * GROUP;
        if level == 0 {
            let last = (first + GROUP).min(self.sides.len());
            (first..last).for_each(|n| each(n, &self.sides[n]));
            return;
        }
        let last = (first + GROUP).min(self.levels[level - 1].len());
        (first..last).for_each(|child| self.descend(level - 1, child, wanted, each));
    }

    /// The rings with as few corners outside a box as will do. Within the box nothing changes, which
    /// makes it quick to look at one place of a large zone.
    pub fn near(&self, place: &Rect) -> Vec<Vec<Point>> {
        // Runs of sides may go from one ring to the next, and areas of several rings are small.
        if self.rings.len() != 1 {
            return self.rings.clone();
        }
        let mut ring = Vec::new();
        self.shorten(self.levels.len() - 1, 0, place, &mut ring);
        vec![ring]
    }

    /// Sides in a box that is elsewhere can be one straight line, as it stays in that box.
    fn shorten(&self, level: usize, at: usize, place: &Rect, ring: &mut Vec<Point>) {
        let Some(bounds) = self.levels[level].get(at) else {
            return;
        };
        let first = at * GROUP;
        if !bounds.intersects(place) {
            let sides = GROUP.pow(level as u32 + 1);
            ring.push(self.sides[at * sides].0);
        } else if level == 0 {
            let last = (first + GROUP).min(self.sides.len());
            ring.extend(self.sides[first..last].iter().map(|side| side.0));
        } else {
            (first..first + GROUP).for_each(|child| self.shorten(level - 1, child, place, ring));
        }
    }

    pub fn sides(&self) -> &[Side] {
        &self.sides
    }

    /// Smaller by `by` on every side, with its corners kept sharp. It is for amounts far below the
    /// size of the area, so sides never vanish.
    pub fn shrunk(&self, by: Nm) -> Self {
        let around = |n: usize, p: Point| {
            let others = self.rings.iter().enumerate().filter(|(other, _)| *other != n);
            others.filter(|(_, ring)| is_inside(ring, p)).count()
        };
        let shrunk = |(n, ring): (usize, &Vec<Point>)| {
            // The way round decides which side is the inside, and holes grow.
            let is_hole = ring.first().is_some_and(|&p| around(n, p) % 2 == 1);
            let inwards = twice_area(ring).signum() * if is_hole { -1.0 } else { 1.0 };
            moved_sides(ring, by as f64 * inwards)
        };
        Self::new(self.rings.iter().enumerate().map(shrunk).collect())
    }
}

fn is_inside(ring: &[Point], p: Point) -> bool {
    let sides = ring.iter().zip(ring.iter().cycle().skip(1));
    sides.filter(|(a, b)| crosses_ray(p, **a, **b)).count() % 2 == 1
}

fn boxes<T>(of: &[T], bounds: impl Fn(&T) -> Rect) -> Vec<Rect> {
    of.chunks(GROUP)
        .map(|run| run.iter().fold(Rect::EMPTY, |all, one| all.union(bounds(one))))
        .collect()
}

/// Whether a line from `p` towards +x passes through the side from `a` to `b`.
fn crosses_ray(p: Point, a: Point, b: Point) -> bool {
    if (a.y > p.y) == (b.y > p.y) {
        return false;
    }
    let (d, v) = (b - a, p - a);
    let side = d.x as i128 * v.y as i128 - d.y as i128 * v.x as i128;
    if d.y > 0 { side > 0 } else { side < 0 }
}

/// Twice the area of a ring, above zero when it runs from +x towards +y.
pub fn twice_area(ring: &[Point]) -> f64 {
    let Some(&origin) = ring.first() else {
        return 0.0;
    };
    let cross = |w: &[Point]| {
        let (a, b) = (w[0] - origin, w[1] - origin);
        a.x as f64 * b.y as f64 - a.y as f64 * b.x as f64
    };
    ring.windows(2).map(cross).sum()
}

/// Every side moved to its left by `by`, where a left turn goes from +x towards +y.
fn moved_sides(ring: &[Point], by: f64) -> Vec<Point> {
    let mut corners: Vec<Point> = ring.to_vec();
    corners.dedup();
    while corners.len() > 1 && corners.first() == corners.last() {
        corners.pop();
    }
    let count = corners.len();
    let left = |a: Point, b: Point| {
        let d = b - a;
        let length = a.distance(b).max(1.0);
        (-d.y as f64 / length, d.x as f64 / length)
    };
    let corner = |n: usize| {
        let (before, at, after) = (corners[(n + count - 1) % count], corners[n], corners[(n + 1) % count]);
        let ((ax, ay), (bx, by_)) = (left(before, at), left(at, after));
        // Both sides move by the same, so the corner goes along the line that halves its angle.
        let reach = (1.0 + ax * bx + ay * by_).max(0.05);
        let step = by / reach;
        Point::new(
            at.x + ((ax + bx) * step).round() as Nm,
            at.y + ((ay + by_) * step).round() as Nm,
        )
    };
    (0..count).map(corner).collect()
}
