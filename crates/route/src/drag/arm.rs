//! The track from what is dragged to the next place that stays.

use ecad_model::{LayerId, Nm, Point, Track, TrackShape};
use ecad_rules::shape::{self, Core, Outline, Part};
use ecad_rules::{Item, ItemId};

use crate::own::{OwnCopper, other_end, part};
use crate::route::{ends, only};
use crate::shape::{Heading, Path, on_leg};
use crate::tool::Pen;

/// It gives way when its end is dragged.
pub(crate) struct Arm {
    pub pen: Pen,
    /// From what is dragged over at most one corner to the place that stays.
    pub path: Path,
    /// The direction in which the track that stays comes to that place.
    pub before: Option<Heading>,
    /// The tracks that go.
    pub gone: Vec<u32>,
    /// What is left of one that goes only up to something that joins it in its middle.
    pub kept: Option<Track>,
}

impl Arm {
    /// Follows a track from a joint, which is so far across, towards one of its ends. What is locked and what is an
    /// arc stays.
    pub fn along(own: OwnCopper, from: Point, across: Nm, track: u32, to: Point) -> Self {
        if !is_movable(own.track(track)) {
            return Self::staying(own, from, across, track);
        }
        let mut arm = Self::at(own, from, track);
        let mut next = Some((track, to));
        while let Some((n, to)) = next {
            next = arm.follow(own, n, (from, across), to);
        }
        arm
    }

    /// Leaves a track where it is, so that a new one leads to its end at the joint.
    pub fn staying(own: OwnCopper, from: Point, across: Nm, track: u32) -> Self {
        let (start, end) = ends(own.track(track));
        let is_near = |p: &Point| p.distance(from) <= across as f64 / 2.0;
        Self::at(own, [start, end].into_iter().find(is_near).unwrap_or(from), track)
    }

    fn at(own: OwnCopper, from: Point, track: u32) -> Self {
        let Track { net, width, layer, .. } = *own.track(track);
        Self {
            pen: Pen { net, width, layer },
            path: Path::at(from),
            before: None,
            gone: Vec::new(),
            kept: None,
        }
    }

    /// Goes along one track, and gives the next if that has to give way too.
    fn follow(&mut self, own: OwnCopper, n: u32, joint: (Point, Nm), to: Point) -> Option<(u32, Point)> {
        let track = own.track(n);
        let from = self.path.end()?;
        self.gone.push(n);
        if let Some(joint) = first_joint(own, n, joint, from, to) {
            self.path.go_to(joint);
            self.kept = part(track, joint, to).flatten();
            self.before = self.kept.map(|_| Heading::of(to, joint));
            return None;
        }
        self.path.go_to(to);
        let [ItemId::Track(m)] = own.at(to, only(track.layer), ItemId::Track(n))[..] else {
            return None;
        };
        let (next, on) = (own.track(m), other_end(own.track(m), to)?);
        let has_corner = self.path.points().len() > 2;
        if !has_corner && is_movable(next) && next.width == track.width && !self.gone.contains(&m) {
            return Some((m, on));
        }
        self.before = matches!(next.shape, TrackShape::Line { .. }).then(|| Heading::of(on, to));
        None
    }

    /// The way from the place that stays up to the last corner before what is dragged.
    pub fn stays(&self) -> Path {
        let points = self.path.points();
        let is_all = points.len() == 1;
        Path::through(points.iter().skip(usize::from(!is_all)).rev().copied())
    }
}

pub(super) fn is_movable(track: &Track) -> bool {
    !track.locked && matches!(track.shape, TrackShape::Line { .. })
}

/// The first place on a track between two others where something of its net joins it that is not joined to the joint
/// that is dragged.
fn first_joint(own: OwnCopper, n: u32, joint: (Point, Nm), from: Point, to: Point) -> Option<Point> {
    let (track, id) = (own.track(n), ItemId::Track(n));
    let (start, end) = ends(track);
    // The track may begin beside the middle of the joint.
    let from = on_leg(from, start, end);
    let half = track.width as f64 / 2.0;
    let outline = |core, half| Outline::new(vec![Part::new(core, half)]);
    let line = outline(Core::Line(from, to), 0.0);
    let ends = [joint, (from, 0), (to, 0)].map(|(p, across)| outline(Core::Point(p), across as f64 / 2.0));
    let near = own.world.near(from, to, track.width, only(track.layer));
    let joints = near.filter_map(|m| {
        let thing = own.world.thing(m);
        if !thing.is_copper_of(own.net) || thing.id == id {
            return None;
        }
        let copper = &thing.body(own.world.board()).copper;
        if ends.iter().any(|end| copper.touches(end)) {
            return None;
        }
        let touched = line.nearest(copper, half)?.from;
        Some(on_leg(middle_of(own, m, (touched, track.layer), half), from, to))
    });
    joints.min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))
}

/// Where a thing that touches a track somewhere is meant to join it: at its middle or its end. What only crosses
/// joins it where the two meet.
fn middle_of(own: OwnCopper, thing: u32, (touched, layer): (Point, LayerId), near: f64) -> Point {
    match own.world.item(thing) {
        Some(Item::Pad(f, p)) => shape::pad_centre(&p.on(layer), &f.place),
        Some(Item::Via(v)) => v.at,
        Some(Item::Track(t)) => {
            let (a, b) = ends(t);
            let end = [a, b].into_iter().find(|p| p.distance(touched) <= near);
            end.unwrap_or(touched)
        }
        _ => touched,
    }
}
