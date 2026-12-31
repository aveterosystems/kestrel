//! The head when tracks and vias of other nets in its way are pushed aside.
//!
//! The head goes the plain way to the pointer. Where what is in the way cannot all be pushed, it goes as far along
//! that way as can be pushed, as KiCad's router does.

use ecad_model::{Nm, Point, TrackShape};

use super::{Mode, Route, head::WORK};
use crate::push::{Piece, Pushed, Pusher};
use crate::search::Cost;
use crate::shape::Path;

/// How much more one move may look at when it pushes than when it walks round: each push looks again at all it
/// has moved.
const MORE_WORK: u64 = 8;

/// How many times the way is halved to find how far along it can be pushed.
const HALVINGS: u64 = 7;

/// How closely the arcs of clicks before are followed by straight pieces when they are kept clear of.
const ARC: Nm = 2_000;

impl Route {
    /// The plain way to `to` with what is in its way pushed aside, whether it gets there, and all that is pushed.
    pub(super) fn pushing(
        &mut self,
        start: Point,
        to: Point,
        cost: &Cost,
        has_via: bool,
        most_work: u64,
    ) -> (Path, bool, Pushed) {
        let path = self.plain(start, to, cost);
        let (base, fixed) = (self.pushed_before(), self.fixed_pieces());
        let most_work = most_work * MORE_WORK;
        if let Some(pushed) = self.push_head(&base, &fixed, &path, has_via, most_work / 2) {
            return (path, true, pushed);
        }
        let (mut low, mut high) = (0.0, path.length());
        let mut best = (Path::at(start), base.clone());
        for _ in 0..HALVINGS {
            let middle = (low + high) / 2.0;
            let part = part_of(&path, middle);
            match self.push_head(&base, &fixed, &part, false, most_work / 2 / HALVINGS) {
                Some(pushed) => {
                    low = middle;
                    best = (part, pushed);
                }
                None => high = middle,
            }
        }
        (best.0, false, best.1)
    }

    /// What a head found in another way pushes aside of what clicks before have pushed. `Some(None)` when they have
    /// pushed nothing, and `None` when the head cannot be laid where it is.
    pub(super) fn after_pushes(&mut self, path: &Path, has_via: bool, most_work: u64) -> Option<Option<Pushed>> {
        let base = self.pushed_before();
        if base.is_empty() || self.options.mode == Mode::Mark {
            return Some(None);
        }
        let fixed = self.fixed_pieces();
        self.push_head(&base, &fixed, path, has_via, most_work * MORE_WORK)
            .map(Some)
    }

    /// What a part of the head pushes aside when it is laid by itself. `None` when it cannot be.
    pub(super) fn pushed_along(&mut self, path: &Path) -> Option<Pushed> {
        let (base, fixed) = (self.pushed_before(), self.fixed_pieces());
        self.push_head(&base, &fixed, path, false, WORK * MORE_WORK)
    }

    /// What the clicks so far have pushed aside.
    pub(super) fn pushed_before(&self) -> Pushed {
        self.stages.last().map(|stage| stage.pushed.clone()).unwrap_or_default()
    }

    fn push_head(
        &mut self,
        base: &Pushed,
        fixed: &[Piece],
        path: &Path,
        has_via: bool,
        most_work: u64,
    ) -> Option<Pushed> {
        let pen = self.pen;
        let mut moving: Vec<Piece> = path.legs().map(|(a, b)| Piece::Leg(pen, a, b)).collect();
        let end = path.end().unwrap_or(self.start_of_head());
        let entry = Some(&self.head.entry).filter(|entry| entry.start() == Some(end));
        for (neck, path) in self.necks.iter().zip([Some(&self.head.exit), entry]) {
            if let (Some(neck), Some(path)) = (neck, path) {
                moving.extend(path.legs().map(|(a, b)| Piece::Leg(neck.pen, a, b)));
            }
        }
        if let Some(drill) = self.drill().filter(|_| has_via) {
            moving.push(Piece::Via(drill, end));
        }
        let pusher = self
            .pusher
            .get_or_insert_with(|| Pusher::new(self.world.clone(), pen.net));
        pusher.push(base, fixed, &moving, most_work)
    }

    /// What the clicks so far have laid, which stays where it is. An arc is kept between its corner and its chords.
    fn fixed_pieces(&self) -> Vec<Piece> {
        let mut pieces = Vec::new();
        for stage in &self.stages {
            let leg = |(a, b)| Piece::Leg(stage.pen, a, b);
            pieces.extend(stage.path.legs().map(leg));
            for shape in &stage.shapes {
                if let TrackShape::Arc(arc) = shape {
                    pieces.extend(arc.flatten(ARC).windows(2).map(|w| leg((w[0], w[1]))));
                }
            }
            pieces.extend(stage.via.as_ref().map(Piece::via));
        }
        pieces
    }
}

/// The first `length` of a path. Slanted legs stay exactly slanted.
pub(crate) fn part_of(path: &Path, length: f64) -> Path {
    let mut part = Path::at(path.start().unwrap_or_default());
    let mut left = length;
    for (a, b) in path.legs() {
        let long = a.distance(b);
        if left >= long {
            part.go_to(b);
            left -= long;
            continue;
        }
        let d = b - a;
        let share = left / long.max(1.0);
        let step = |v: Nm| (v as f64 * share).round() as Nm;
        let to = match d.x.abs() == d.y.abs() {
            true => a + Point::new(d.x.signum() * step(d.x.abs()), d.y.signum() * step(d.x.abs())),
            false => a + Point::new(step(d.x), step(d.y)),
        };
        part.go_to(to);
        break;
    }
    part
}
