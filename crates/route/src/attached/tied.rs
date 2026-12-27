//! Tracks from what moves to a place that stays.

use ecad_model::{Board, Nm, Point, TrackShape};
use ecad_rules::ItemId;

use super::moving::{Moving, is_on, touching};
use crate::drag::Arm;
use crate::own::OwnCopper;
use crate::route::ends;
use crate::shape::on_leg;
use crate::world::World;

pub(super) struct Tied {
    /// The pad or other copper that it hangs on.
    on: ItemId,
    /// Where it does, which moves with that.
    pub from: Point,
    pub arm: Arm,
    /// It leads to something else that moves, and keeps its shape.
    pub is_rigid: bool,
}

impl Tied {
    /// Whether what it hangs on still has copper on its layer.
    pub fn is_joined(&self, board: &Board) -> bool {
        is_on(self.on, self.arm.pen.layer, board)
    }
}

pub(super) fn find(world: &World, moving: &Moving) -> Vec<Tied> {
    let mut contacts: Vec<Contact> = Vec::new();
    for &n in &moving.copper {
        for other in touching(world, n) {
            match world.thing(other).id {
                ItemId::Track(track) if !moving.ids.contains(&ItemId::Track(track)) => {
                    contacts.extend(Contact::of(world, n, track));
                }
                _ => {}
            }
        }
    }
    contacts.sort_by_key(|contact| contact.holds);
    let mut all: Vec<Tied> = Vec::new();
    for contact in contacts {
        if all.iter().any(|tied| contact.is_led_to(world, tied)) {
            continue;
        }
        for to in contact.leads_to {
            let tied = tie(world, moving, (contact.on, contact.from), (contact.track, to));
            if !(tied.is_rigid && all.iter().any(|other| is_same_way(other, &tied))) {
                all.push(tied);
            }
        }
    }
    all
}

/// How firmly a track is joined to a thing.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Holds {
    ByEnd,
    Through,
    /// Only the width of the track reaches it.
    ByRim,
}

/// Where a track is joined to something that moves.
struct Contact {
    on: u32,
    track: u32,
    holds: Holds,
    from: Point,
    /// The ends that the track leads to from there.
    leads_to: Vec<Point>,
}

impl Contact {
    fn of(world: &World, on: u32, track: u32) -> Option<Self> {
        let (thing, board) = (world.thing(on), world.board());
        let copper = &thing.body(board).copper;
        let (start, end) = ends(&board.tracks[track as usize]);
        let contact = |holds, from, leads_to| {
            Some(Self {
                on,
                track,
                holds,
                from,
                leads_to,
            })
        };
        match (copper.contains(start), copper.contains(end)) {
            (true, true) => None,
            (true, false) => contact(Holds::ByEnd, start, vec![end]),
            (false, true) => contact(Holds::ByEnd, end, vec![start]),
            (false, false) => {
                let (min, max) = (thing.bounds.min, thing.bounds.max);
                let middle = Point::new((min.x + max.x) / 2, (min.y + max.y) / 2);
                let TrackShape::Line { .. } = board.tracks[track as usize].shape else {
                    let is_first = start.distance(middle) <= end.distance(middle);
                    let (near, far) = if is_first { (start, end) } else { (end, start) };
                    return contact(Holds::ByRim, near, vec![far]);
                };
                let from = on_leg(middle, start, end);
                let holds = if copper.contains(from) {
                    Holds::Through
                } else {
                    Holds::ByRim
                };
                contact(holds, from, [start, end].into_iter().filter(|to| *to != from).collect())
            }
        }
    }

    /// Whether another track that is laid again goes along this one, or leads to where this one starts.
    fn is_led_to(&self, world: &World, tied: &Tied) -> bool {
        let track = &world.board().tracks[self.track as usize];
        if tied.arm.pen.layer != track.layer || tied.arm.pen.net != track.net {
            return false;
        }
        let (start, end) = ends(track);
        let has = |p: Point| tied.arm.path.points().contains(&p);
        match self.holds {
            // Two pads may share the end of a track.
            Holds::ByEnd => tied.from == self.from && tied.arm.gone.contains(&self.track),
            Holds::Through => false,
            Holds::ByRim => tied.arm.gone.contains(&self.track) || has(start) || has(end),
        }
    }
}

fn tie(world: &World, moving: &Moving, (n, from): (u32, Point), (track, to): (u32, Point)) -> Tied {
    let thing = world.thing(n);
    let own = OwnCopper { world, net: thing.net };
    let across = across(world, n).max(own.track(track).width);
    let is_held = |n: &u32| moving.is_held(ItemId::Track(*n));
    let mut arm = Arm::along(own, from, across, track, to);
    if arm.gone.iter().any(is_held) {
        arm = Arm::staying(own, from, across, track);
    }
    let end = arm.path.end().filter(|_| !arm.path.is_empty());
    let is_rigid = end.is_some_and(|end| moving.has(world, own.track(track), end));
    Tied {
        on: thing.id,
        from,
        arm,
        is_rigid,
    }
}

/// The narrower side of a thing.
fn across(world: &World, n: u32) -> Nm {
    let bounds = world.thing(n).bounds;
    (bounds.max.x - bounds.min.x).min(bounds.max.y - bounds.min.y)
}

/// Whether two lead along the same copper, each from the end of the other.
fn is_same_way(a: &Tied, b: &Tied) -> bool {
    let (one, other) = (a.arm.path.points(), b.arm.path.points());
    a.is_rigid && a.arm.pen == b.arm.pen && one.iter().eq(other.iter().rev())
}
