//! The two tracks of a pair either side of their middle line, half the pitch from it, and how each leads in from
//! where it starts and out to where it ends: straight on until past both and as far again as it is held apart there,
//! then in to the pitch at 45 degrees.

use ecad_model::Point;

use crate::shape::offset;

/// The track of each half, for a middle line that starts between `from` and may end between `to`. `pitch` is from
/// the middle of one track to the middle of the other. `holds` is how far each goes straight out from `from` and
/// into `to`, as far apart as they are there, before it comes in to the pitch.
pub(crate) fn halves(
    middle: &[Point],
    from: [Point; 2],
    to: Option<[Point; 2]>,
    pitch: f64,
    holds: [f64; 2],
) -> [Vec<Point>; 2] {
    let mut middle = middle.to_vec();
    middle.dedup();
    if middle.len() < 2 {
        return [0, 1].map(|n| [Some(from[n]), to.map(|to| to[n])].into_iter().flatten().collect());
    }
    let side = side_of(&middle, from[0]);
    let mut out = [0, 1].map(|n| {
        let by = if n == 0 { side } else { -side } * pitch / 2.0;
        let mut half = offset(&middle, by);
        lead(&mut half, &middle, from, n, by, holds[0]);
        half
    });
    if let Some(to) = to {
        middle.reverse();
        for (n, half) in out.iter_mut().enumerate() {
            half.reverse();
            let by = if n == 0 { -side } else { side } * pitch / 2.0;
            lead(half, &middle, to, n, by, holds[1]);
            half.reverse();
        }
    }
    out
}

/// 1 when a place is to the left of the first leg, and -1 when it is to the right.
pub(super) fn side_of(middle: &[Point], at: Point) -> f64 {
    let (a, b) = (middle[0], middle[1]);
    let cross = (b.x - a.x) as f64 * (at.y - a.y) as f64 - (b.y - a.y) as f64 * (at.x - a.x) as f64;
    if cross < 0.0 { -1.0 } else { 1.0 }
}

/// Puts the lead from `ends[n]` in place of the start of a half that is `by` to the left of the middle line.
fn lead(half: &mut Vec<Point>, middle: &[Point], ends: [Point; 2], n: usize, by: f64, hold: f64) {
    let (start, next) = (middle[0], middle[1]);
    let length = start.distance(next).max(1.0);
    let along = ((next.x - start.x) as f64 / length, (next.y - start.y) as f64 / length);
    let left = (-along.1, along.0);
    let frame = |p: Point| {
        let (dx, dy) = ((p.x - start.x) as f64, (p.y - start.y) as f64);
        (dx * along.0 + dy * along.1, dx * left.0 + dy * left.1)
    };
    let place = |(t, o): (f64, f64)| {
        Point::new(
            start.x + (along.0 * t + left.0 * o).round() as i64,
            start.y + (along.1 * t + left.1 * o).round() as i64,
        )
    };
    let (own, other) = (frame(ends[n]), frame(ends[1 - n]));
    // Both go straight on until past both ends and the hold, then in to the pitch at 45 degrees.
    let past = own.0.max(other.0).max(0.0).max(hold);
    let into = past + (by - own.1).abs();
    let mut lead = vec![ends[n]];
    // The leg after the first corner of the half starts a little before the corner of the middle line.
    let room = length - by.abs();
    if into <= room {
        if past - own.0 > 1.0 {
            lead.push(place((past, own.1)));
        }
        lead.push(place((into, by)));
        half.remove(0);
    } else {
        // Too short a first leg to lead in straight: it goes to the first corner directly.
        half.remove(0);
    }
    lead.append(half);
    lead.dedup();
    *half = lead;
}

/// The nearest that the middles of the two tracks come to each other.
pub(crate) fn nearest(halves: &[Vec<Point>; 2]) -> f64 {
    let mut nearest = f64::INFINITY;
    for a in halves[0].windows(2) {
        for b in halves[1].windows(2) {
            nearest = nearest.min(between(a[0], a[1], b[0], b[1]));
        }
    }
    nearest
}

fn between(a: Point, b: Point, c: Point, d: Point) -> f64 {
    let crosses = |p: Point, q: Point, r: Point, s: Point| {
        let side = |o: Point, x: Point, y: Point| {
            ((x.x - o.x) as f64 * (y.y - o.y) as f64 - (x.y - o.y) as f64 * (y.x - o.x) as f64).signum()
        };
        side(p, q, r) * side(p, q, s) < 0.0 && side(r, s, p) * side(r, s, q) < 0.0
    };
    if crosses(a, b, c, d) {
        return 0.0;
    }
    let to = |p: Point, s: Point, e: Point| p.distance(crate::shape::on_leg(p, s, e));
    to(a, c, d).min(to(b, c, d)).min(to(c, a, b)).min(to(d, a, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new((x * 1e6) as i64, (y * 1e6) as i64)
    }

    #[test]
    fn pads_further_apart_lead_in_to_the_pitch() {
        let middle = [p(0.0, 0.0), p(5.0, 0.0), p(8.0, 3.0)];
        let [a, b] = halves(&middle, [p(0.0, 0.5), p(0.0, -0.5)], None, 0.4e6, [0.0; 2]);
        assert_eq!(a[0], p(0.0, 0.5));
        assert_eq!(b[0], p(0.0, -0.5));
        // In to 0.2 mm either side within 0.3 mm, at 45 degrees.
        assert_eq!(a[1], p(0.3, 0.2));
        assert_eq!(b[1], p(0.3, -0.2));
        assert!((nearest(&[a, b]) - 0.4e6).abs() < 2.0);
    }

    #[test]
    fn halves_held_apart_go_straight_out_before_they_come_in() {
        let middle = [p(0.0, 0.0), p(5.0, 0.0)];
        let [a, b] = halves(&middle, [p(0.0, 0.5), p(0.0, -0.5)], None, 0.4e6, [2e6, 0.0]);
        // As far apart as the pads for 2 mm, then in to 0.2 mm either side within 0.3 mm more.
        assert_eq!(a[..3], [p(0.0, 0.5), p(2.0, 0.5), p(2.3, 0.2)]);
        assert_eq!(b[..3], [p(0.0, -0.5), p(2.0, -0.5), p(2.3, -0.2)]);
    }

    #[test]
    fn halves_end_on_their_own_pads() {
        let middle = [p(0.0, 0.0), p(10.0, 0.0)];
        let [a, b] = halves(
            &middle,
            [p(0.0, -0.2), p(0.0, 0.2)],
            Some([p(10.0, -0.3), p(10.0, 0.3)]),
            0.4e6,
            [0.0; 2],
        );
        assert_eq!((*a.last().unwrap(), *b.last().unwrap()), (p(10.0, -0.3), p(10.0, 0.3)));
        assert!((nearest(&[a, b]) - 0.4e6).abs() < 2.0);
    }
}
