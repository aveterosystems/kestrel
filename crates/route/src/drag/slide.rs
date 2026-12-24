//! A leg that keeps its direction while its neighbours grow and shrink.

use ecad_model::{Nm, Point};

use super::Drag;
use crate::route::Mode;
use crate::shape::{Path, unit};

/// A direction as a step in each axis.
type Step = (f64, f64);

impl Drag {
    /// Whether the leg got to the pointer.
    pub(super) fn slide_to(&mut self, pointer: Point) -> bool {
        let Some(along) = self.direction() else { return false };
        // Even, so that slanted legs meet on whole nanometres.
        let far = |to: Point| 2 * (off(along, self.held.at, to) / 2.0).round() as Nm;
        let (mut free, mut blocked) = (far(self.at), far(pointer));
        if self.slide_by(along, blocked) {
            return true;
        }
        while (blocked - free).abs() > 2 {
            let middle = (free + blocked) / 4 * 2;
            if middle == free || middle == blocked {
                break;
            }
            if self.slide_by(along, middle) {
                free = middle;
            } else {
                blocked = middle;
            }
        }
        false
    }

    fn direction(&self) -> Option<Step> {
        let [first, second] = &self.held.arms[..] else {
            return None;
        };
        let a = first.path.points().get(1)?;
        let b = second.path.points().get(1)?;
        Some(unit(*a, *b))
    }

    /// Moves the leg over by so much, if there is room.
    fn slide_by(&mut self, along: Step, far: Nm) -> bool {
        let far = far as f64;
        let [first, second] = &self.held.arms[..] else {
            return false;
        };
        let one = end(&first.path.points()[1..], along, along, far);
        let other = end(&second.path.points()[1..], along, (-along.0, -along.1), far);
        let (Some(&a), Some(&b)) = (one.last(), other.last()) else {
            return false;
        };
        let is_turned = dot(along, b - a) < 0.0;
        let path = Path::through(one.into_iter().chain(other.into_iter().rev()));
        let room = &mut self.rooms[0];
        let is_free = self.mode == Mode::Mark || path.legs().all(|(a, b)| room.is_clear(a, b));
        // Pulled further, it would fold back over what it hangs on.
        let is_folded = path.sharp_corners() > self.held.sharp_corners();
        if is_turned || is_folded || !is_free {
            return false;
        }
        self.paths = vec![(first.pen, path)];
        let across = (-along.1, along.0);
        self.at = go(self.held.at, across, far / dot_of(along, along));
        true
    }
}

/// One end of the leg when that has moved over by `far`: from the place that stays to where the leg begins.
/// `rest` is that end as it was, and what comes after it.
fn end(rest: &[Point], along: Step, inward: Step, far: f64) -> Vec<Point> {
    let Some(&corner) = rest.first() else { return Vec::new() };
    let Some(&stays) = rest.get(1) else {
        return join(corner, along, inward, far);
    };
    let neighbour = unit(stays, corner);
    let across = cross(along, neighbour);
    if across.abs() < 1e-6 {
        return join(corner, along, inward, far);
    }
    let moved = go(corner, neighbour, far / across);
    if dot(neighbour, moved - stays) >= 0.0 {
        return vec![stays, moved];
    }
    // The neighbour is used up.
    join(stays, along, inward, far - off(along, corner, stays))
}

/// From a place that stays to the leg, which is `far` away, at half a square corner.
fn join(stays: Point, along: Step, inward: Step, far: f64) -> Vec<Point> {
    let side = far.signum();
    let slant = (inward.0 - along.1 * side, inward.1 + along.0 * side);
    vec![stays, go(stays, slant, far.abs() / dot_of(along, along))]
}

fn go(from: Point, step: Step, times: f64) -> Point {
    from + Point::new((step.0 * times).round() as Nm, (step.1 * times).round() as Nm)
}

/// How far a place is beside the line through `from`, in the unit of `along`.
fn off(along: Step, from: Point, to: Point) -> f64 {
    let d = to - from;
    cross(along, (d.x as f64, d.y as f64))
}

fn cross(a: Step, b: Step) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

fn dot(a: Step, b: Point) -> f64 {
    dot_of(a, (b.x as f64, b.y as f64))
}

fn dot_of(a: Step, b: Step) -> f64 {
    a.0 * b.0 + a.1 * b.1
}
