//! How something was moved, found by comparing where it was with where it is.
//!
//! What the model has no place for, such as the curved side of an outline, is then moved the same way.

use ecad_model::*;

/// Taken from `from`, turned over its level line if `over`, then turned, then put at `to`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Motion {
    from: Point,
    to: Point,
    /// Anticlockwise, in degrees.
    pub turn: f64,
    pub over: bool,
}

/// How far a point may be off after a few turns, each of which rounds it to a whole nanometre.
const ROUNDED: f64 = 100.0;

/// The direction of a line, as [`Point::rotated`] turns it.
fn direction(from: Point, to: Point) -> f64 {
    let d = to - from;
    (-d.y as f64).atan2(d.x as f64).to_degrees()
}

impl Motion {
    /// What happens to the inside of a part that is turned over.
    pub const OVER: Self = Self {
        from: Point::ZERO,
        to: Point::ZERO,
        turn: 0.0,
        over: true,
    };
    pub const NONE: Self = Self {
        over: false,
        ..Self::OVER
    };

    pub fn of_part(old: &Footprint, new: &Footprint) -> Self {
        let (a, b, over) = (old.place, new.place, old.side != new.side);
        Self {
            from: a.at,
            to: b.at,
            turn: if over { b.angle + a.angle } else { b.angle - a.angle },
            over,
        }
    }

    pub fn of_text(old: &Text, new: &Text) -> Self {
        let over = old.style.mirrored != new.style.mirrored;
        Self {
            from: old.at,
            to: new.at,
            turn: if over {
                new.angle + old.angle - 180.0
            } else {
                new.angle - old.angle
            },
            over,
        }
    }

    /// `None` when the points did not all move together.
    pub fn between(old: &[Point], new: &[Point]) -> Option<Self> {
        if old.len() != new.len() {
            return None;
        }
        let (&from, &to) = (old.first()?, new.first()?);
        let far = (0..old.len()).max_by(|&a, &b| from.distance(old[a]).total_cmp(&from.distance(old[b])))?;
        let (before, after) = (direction(from, old[far]), direction(to, new[far]));
        let motions =
            [(false, after - before), (true, after + before)].map(|(over, turn)| Self { from, to, turn, over });
        // An angle that someone typed has few digits.
        let round = |m: Self| Self {
            turn: (m.turn * 1e3).round() / 1e3,
            ..m
        };
        let off = |m: &Self| {
            old.iter()
                .zip(new)
                .map(|(&a, &b)| m.point(a).distance(b))
                .fold(0.0, f64::max)
        };
        let all = [round(motions[0]), round(motions[1]), motions[0], motions[1]];
        let close = all.into_iter().find(|m| off(m) <= 2.0);
        close.or_else(|| {
            let best = motions.into_iter().min_by(|a, b| off(a).total_cmp(&off(b)))?;
            (off(&best) <= ROUNDED).then_some(best)
        })
    }

    pub fn point(&self, p: Point) -> Point {
        self.vector(p - self.from) + self.to
    }

    /// Where something points afterwards.
    pub fn vector(&self, v: Point) -> Point {
        let v = if self.over { Point::new(v.x, -v.y) } else { v };
        v.rotated(self.turn)
    }

    /// The angle of a text box or barcode, whose letters are mirrored when it is turned over.
    pub fn angle(&self, angle: f64) -> f64 {
        let new = if self.over {
            self.turn + 180.0 - angle
        } else {
            angle + self.turn
        };
        ((new * 1e9).round() / 1e9).rem_euclid(360.0)
    }

    pub fn is_none(&self) -> bool {
        *self
            == Self {
                from: self.to,
                ..Self::NONE
            }
            || (self.from == self.to && !self.over && self.turn == 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_motion_is_found_again_from_the_points_it_moved() {
        let points = [(0, 0), (40_000_000, 0), (40_000_000, 7_000_000), (3, 5)].map(|(x, y)| Point::new(x, y));
        for over in [false, true] {
            for turn in [0.0, 90.0, -37.5, 180.0] {
                let motion = Motion {
                    from: points[0],
                    to: Point::new(123, -456),
                    turn,
                    over,
                };
                let moved = points.map(|p| motion.point(p));
                let found = Motion::between(&points, &moved).unwrap();
                assert_eq!(found.over, over);
                assert!(
                    points
                        .iter()
                        .zip(moved)
                        .all(|(&p, q)| found.point(p).distance(q) <= 2.0)
                );
            }
        }
        assert_eq!(Motion::between(&points, &[Point::ZERO; 4]), None);
    }
}
