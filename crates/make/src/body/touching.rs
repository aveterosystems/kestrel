//! Which pieces of a body touch, and which lie inside another, by looking through them along straight lines.

use glam::DVec3;

use super::Built;
use super::carving::reach;
use super::shaping::Triangle;

/// How far apart two pieces can be and still touch, in millimetres: less than any drawing gives.
const TOUCH: f64 = 0.02;
/// Lines looked along, across each side of the room that two pieces share.
const LINES: usize = 32;

/// One copy of a piece.
pub(super) struct Copy<'a> {
    /// The number of its piece, and of the copy in it.
    pub of: (usize, usize),
    triangles: &'a [Triangle],
    by: DVec3,
    pub room: [DVec3; 2],
}

/// Every copy of every piece.
pub(super) fn copies(built: &Built) -> Vec<Copy<'_>> {
    let pieces = built.pieces.iter().enumerate();
    let all = pieces.flat_map(|(i, piece)| {
        let [low, high] = reach(&piece.triangles);
        piece.copies.iter().enumerate().map(move |(k, by)| Copy {
            of: (i, k),
            triangles: &piece.triangles,
            by: *by,
            room: [low + by, high + by],
        })
    });
    all.collect()
}

impl Copy<'_> {
    pub fn corners(&self) -> impl Iterator<Item = DVec3> + '_ {
        self.triangles.iter().flat_map(|t| t.at).map(|p| p + self.by)
    }

    pub fn touches(&self, other: &Copy) -> bool {
        let low = self.room[0].max(other.room[0]);
        let high = self.room[1].min(other.room[1]);
        if (high - low).min_element() < -TOUCH {
            return false;
        }
        (0..3).any(|axis| {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            if high[u] - low[u] < 1e-6 || high[v] - low[v] < 1e-6 {
                return false;
            }
            let window = [[low[u], high[u]], [low[v], high[v]]];
            let (mine, others) = (self.facing(axis, window), other.facing(axis, window));
            let at = |i: usize, [low, high]: [f64; 2]| low + (high - low) * (i as f64 + 0.4871) / LINES as f64;
            (0..LINES * LINES).any(|i| {
                let line = [at(i / LINES, window[0]), at(i % LINES, window[1])];
                let (a, b) = (within(&mine, axis, line), within(&others, axis, line));
                a.iter()
                    .any(|a| b.iter().any(|b| a[0] <= b[1] + TOUCH && b[0] <= a[1] + TOUCH))
            })
        })
    }

    /// Whether nothing of it can be seen, as all of it lies in the other.
    pub fn is_inside(&self, other: &Copy) -> bool {
        let is_in_room = self.room[0].cmpge(other.room[0]).all() && self.room[1].cmple(other.room[1]).all();
        is_in_room
            && self.triangles.iter().all(|t| {
                let middle = (t.at[0] + t.at[1] + t.at[2]) / 3.0 + self.by;
                // Beside the point, as lines through a corner or an edge are counted twice or not at all.
                let line = [middle.x + 1.37e-4, middle.y + 2.11e-4];
                let window = line.map(|at| [at, at]);
                let all = within(&other.facing(2, window), 2, line);
                all.iter()
                    .any(|[low, high]| *low + 1e-3 < middle.z && middle.z < *high - 1e-3)
            })
    }

    /// Its triangles that can be met in a window, seen along an axis.
    fn facing(&self, axis: usize, window: [[f64; 2]; 2]) -> Vec<[DVec3; 3]> {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let moved = self.triangles.iter().map(|t| t.at.map(|p| p + self.by));
        let is_near = |t: &[DVec3; 3]| {
            [(u, window[0]), (v, window[1])]
                .iter()
                .all(|(axis, [low, high])| t.iter().any(|p| p[*axis] >= *low) && t.iter().any(|p| p[*axis] <= *high))
        };
        moved.filter(is_near).collect()
    }
}

/// From where to where a line along an axis is inside a closed surface.
fn within(triangles: &[[DVec3; 3]], axis: usize, [x, y]: [f64; 2]) -> Vec<[f64; 2]> {
    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut met: Vec<f64> = triangles
        .iter()
        .filter_map(|[a, b, c]| {
            let side = |p: &DVec3, q: &DVec3| (q[u] - p[u]) * (y - p[v]) - (q[v] - p[v]) * (x - p[u]);
            let parts = [side(b, c), side(c, a), side(a, b)];
            let whole: f64 = parts.iter().sum();
            let is_in = parts.iter().all(|part| *part > 0.0) || parts.iter().all(|part| *part < 0.0);
            is_in.then(|| (a[axis] * parts[0] + b[axis] * parts[1] + c[axis] * parts[2]) / whole)
        })
        .collect();
    met.sort_by(f64::total_cmp);
    met.as_chunks::<2>().0.to_vec()
}
