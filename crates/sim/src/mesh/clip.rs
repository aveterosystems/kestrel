//! Outlines cut down to one square.

use ecad_model::Point;

use super::Xy;

/// Closed outlines clipped to one square.
#[derive(Clone, Debug, Default)]
pub(crate) struct Clip {
    pub(super) points: Vec<Xy>,
    /// Where each ring ends in `points`.
    pub(super) ends: Vec<u32>,
}

impl Clip {
    pub(crate) fn new(rings: &[Vec<Point>]) -> Self {
        let mut out = Self::default();
        for ring in rings {
            out.points.extend(ring.iter().map(|p| [p.x as f64, p.y as f64]));
            out.ends.push(out.points.len() as u32);
        }
        out
    }

    pub(super) fn rings(&self) -> impl Iterator<Item = &[Xy]> {
        let mut from = 0;
        self.ends.iter().map(move |&end| {
            let ring = &self.points[from..end as usize];
            from = end as usize;
            ring
        })
    }

    pub(super) fn edges(&self) -> impl Iterator<Item = (Xy, Xy)> {
        self.rings()
            .flat_map(|r| (0..r.len()).map(move |i| (r[i], r[(i + 1) % r.len()])))
    }

    /// What lies on one side of an upright or level line. Clipped edges run along the line.
    pub(super) fn half(&self, axis: usize, line: f64, above: bool) -> Self {
        let inside = |p: Xy| if above { p[axis] >= line } else { p[axis] <= line };
        let mut out = Self::default();
        for ring in self.rings() {
            let start = out.points.len();
            let mut put = |p: Xy| {
                // Back and forth along the line adds nothing, so only the ends of a run are kept.
                if let [.., a, b] = out.points[start..]
                    && a[axis] == line
                    && b[axis] == line
                    && p[axis] == line
                {
                    out.points.pop();
                }
                if out.points[start..].last() != Some(&p) {
                    out.points.push(p);
                }
            };
            let Some(&last) = ring.last() else { continue };
            let mut from = last;
            for &to in ring {
                if inside(from) != inside(to) {
                    let t = (line - from[axis]) / (to[axis] - from[axis]);
                    let mut cross = [0.0; 2];
                    cross[axis] = line;
                    cross[1 - axis] = from[1 - axis] + t * (to[1 - axis] - from[1 - axis]);
                    put(cross);
                }
                if inside(to) {
                    put(to);
                }
                from = to;
            }
            if out.points.len() - start < 3 {
                out.points.truncate(start);
            } else {
                out.ends.push(out.points.len() as u32);
            }
        }
        out
    }

    pub(crate) fn quarters(&self, mid: Xy) -> [Self; 4] {
        let (left, right) = (self.half(0, mid[0], false), self.half(0, mid[0], true));
        [
            left.half(1, mid[1], false),
            right.half(1, mid[1], false),
            left.half(1, mid[1], true),
            right.half(1, mid[1], true),
        ]
    }

    pub(crate) fn contains(&self, p: Xy) -> bool {
        let mut turns = 0;
        for (a, b) in self.edges() {
            let side = (b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1]);
            if a[1] <= p[1] && b[1] > p[1] && side > 0.0 {
                turns += 1;
            } else if a[1] > p[1] && b[1] <= p[1] && side < 0.0 {
                turns -= 1;
            }
        }
        turns != 0
    }
}
