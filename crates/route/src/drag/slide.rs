//! A leg that keeps its direction while its neighbours grow and shrink.

use ecad_model::{Nm, Point};

use super::tracks::TrackDrag;
use crate::shape::{Path, unit};

/// A direction as a step in each axis.
type Step = (f64, f64);

impl TrackDrag {
    /// Whether the leg got to the pointer.
    pub(super) fn slide_to(&mut self, pointer: Point) -> bool {
        let Some(along) = self.direction() else { return false };
        let (mut free, mut blocked) = (self.far(along, self.at), self.far(along, pointer));
        if self.slide_both(along, blocked) {
            return true;
        }
        while (blocked - free).abs() > 2 {
            let middle = (free + blocked) / 4 * 2;
            if middle == free || middle == blocked {
                break;
            }
            if self.slide_both(along, middle) {
                free = middle;
            } else {
                blocked = middle;
            }
        }
        false
    }

    /// The way it would take at the pointer, whether there is room for that or not.
    pub(super) fn path_at(&self, pointer: Point) -> Option<Path> {
        let along = self.direction()?;
        self.path_by(along, self.far(along, pointer))
    }

    /// Moves the leg, and the leg of the other half of a pair beside it, over by so much, if there is room for both.
    fn slide_both(&mut self, along: Step, far: Nm) -> bool {
        let before = self.spot();
        if self.slide_by(along, far) && self.mate_follows() {
            return true;
        }
        self.go_back(before);
        false
    }

    /// How far the leg has to move over to be at a place. Even, so that slanted legs meet on whole nanometres.
    pub(super) fn far(&self, along: Step, to: Point) -> Nm {
        2 * (off(along, self.held.at, to) / 2.0).round() as Nm
    }

    pub(super) fn direction(&self) -> Option<Step> {
        let [first, second] = &self.held.arms[..] else {
            return None;
        };
        let a = first.path.points().get(1)?;
        let b = second.path.points().get(1)?;
        Some(unit(*a, *b))
    }

    /// Moves the leg over by so much, if there is room.
    pub(super) fn slide_by(&mut self, along: Step, far: Nm) -> bool {
        let Some(path) = self.path_by(along, far) else {
            return false;
        };
        let room = &mut self.rooms[0];
        if !self.mode.goes_through() && !path.legs().all(|(a, b)| room.is_clear(a, b)) {
            return false;
        }
        self.paths = vec![(self.held.arms[0].pen, path)];
        let across = (-along.1, along.0);
        self.at = go(self.held.at, across, far as f64 / dot_of(along, along));
        true
    }

    /// The way with the leg moved over by so much. `None` where that would turn it round.
    fn path_by(&self, along: Step, far: Nm) -> Option<Path> {
        let far = far as f64;
        let [first, second] = &self.held.arms[..] else {
            return None;
        };
        let one = end(&first.path.points()[1..], along, along, far);
        let other = end(&second.path.points()[1..], along, (-along.0, -along.1), far);
        let is_turned = dot(along, *other.last()? - *one.last()?) < 0.0;
        let path = Path::through(one.into_iter().chain(other.into_iter().rev()));
        // Pulled further, it would fold back over what it hangs on.
        let is_folded = path.sharp_corners() > self.held.sharp_corners();
        (!is_turned && !is_folded).then_some(path)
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
