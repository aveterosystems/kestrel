//! Old tracks that new ones make needless.
//!
//! The new tracks join two places. When an old way between the same two places leads to nothing else, it goes:
//! its tracks have no side branches, its vias join no other copper, and nothing on it is locked. Of a track
//! that the new one starts or ends in the middle of, the rest stays.

use ecad_edit::Item as Edited;
use ecad_model::{Point, Track};
use ecad_rules::shape::{Core, Outline, Part};
use ecad_rules::{Item, ItemId};

use super::Route;
use super::result::Laid;
use super::spot::{ends, only};
use crate::own::{OwnCopper, is_between, other_end, part};
use crate::world::Kind;

#[derive(Default)]
pub(super) struct Replaced {
    pub items: Vec<Edited>,
    /// What is left of tracks that only partly go.
    pub kept: Vec<Track>,
}

/// An end of the new tracks.
#[derive(Clone, Copy)]
struct End {
    at: Point,
    item: ItemId,
}

pub(super) fn by(route: &Route, laid: &Laid) -> Replaced {
    let from = route.origin.item.map(|item| End {
        at: route.origin.at,
        item,
    });
    let last = route.stages.last().and_then(|stage| stage.on);
    let to = last.map(|spot| End {
        at: spot.at,
        item: spot.item,
    });
    let (Some(from), Some(to)) = (from, to) else {
        return Replaced::default();
    };
    if laid.tracks.is_empty() || from.at == to.at {
        return Replaced::default();
    }
    let old = OwnCopper {
        world: &route.world,
        net: route.pen.net,
    };
    let mut ways = old.ways_out(from).into_iter();
    ways.find_map(|(track, on)| old.follow(from, track, on, to))
        .unwrap_or_default()
}

/// More than any net has in one line.
const LONGEST: usize = 10_000;

impl OwnCopper<'_> {
    /// The tracks that lead away from an end, each with the end of it to go to.
    fn ways_out(&self, from: End) -> Vec<(u32, Point)> {
        if let ItemId::Track(n) = from.item {
            let (start, end) = ends(self.track(n));
            let own = [start, end].into_iter().filter(|&p| p != from.at).map(|p| (n, p));
            // At the end of a track others go on from there.
            let others = self.at(from.at, only(self.track(n).layer), from.item);
            return own.chain(self.leading_from(from.at, &others)).collect();
        }
        let layers = match from.item.find(self.world.board()) {
            Some(Item::Pad(..) | Item::Via(_)) => self.world.copper(),
            _ => return Vec::new(),
        };
        self.leading_from(from.at, &self.at(from.at, layers, from.item))
    }

    /// Everything that goes when `track` is left towards `on`, if that leads to `to` and nowhere else.
    fn follow(&self, from: End, track: u32, on: Point, to: End) -> Option<Replaced> {
        let mut gone = Replaced::default();
        let (mut n, mut start, mut end) = (track, from.at, on);
        for _ in 0..LONGEST {
            let track = self.track(n);
            if track.locked || gone.items.contains(&Edited::Track(n)) {
                return None;
            }
            gone.items.push(Edited::Track(n));
            if from.item == ItemId::Track(n) {
                gone.kept.extend(part(track, other_end(track, end)?, from.at)?);
            }
            let arrives = to.item == ItemId::Track(n) && is_between(to.at, start, end);
            if arrives {
                gone.kept.extend(part(track, to.at, end)?);
                end = to.at;
            }
            if self.has_branch(n, (start, end), [from, to]) {
                return None;
            }
            let next = self.at(end, only(track.layer), ItemId::Track(n));
            // A track that the new one ends in the middle of goes as well, up to there.
            let is_there = !matches!(to.item, ItemId::Track(_)) || to.at.distance(end) <= track.width as f64 / 2.0;
            if arrives || (is_there && next.contains(&to.item)) {
                return Some(gone);
            }
            if self.world.pour_at(end, only(track.layer), Some(self.net)).is_some() {
                return None;
            }
            let (next, via) = self.only_next(n, &next)?;
            gone.items.extend(via);
            let on = other_end(self.track(next), end)?;
            (n, start, end) = (next, end, on);
        }
        None
    }

    /// The one track that goes on from a joint after `came`, through a via if there is one.
    fn only_next(&self, came: u32, joint: &[ItemId]) -> Option<(u32, Option<Edited>)> {
        match *joint {
            [ItemId::Track(n)] => Some((n, None)),
            [id @ ItemId::Via(v)] => {
                let via = &self.world.board().vias[v as usize];
                let is_poured = self.world.pour_at(via.at, via.pads, Some(self.net)).is_some();
                let mut others = self.at(via.at, via.pads, id);
                others.retain(|&other| other != ItemId::Track(came));
                match others[..] {
                    [ItemId::Track(n)] if !via.locked && !is_poured => Some((n, Some(Edited::Via(v)))),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Whether something of the net joins a track between two places on it.
    fn has_branch(&self, n: u32, (start, end): (Point, Point), ends_of_new: [End; 2]) -> bool {
        let track = self.track(n);
        let id = ItemId::Track(n);
        let half = track.width / 2;
        let own = Outline::new(vec![Part::new(Core::Line(start, end), half as f64)]);
        let near = self.world.near(start, end, half, only(track.layer));
        let joints: Vec<ItemId> = [start, end]
            .into_iter()
            .flat_map(|p| self.at(p, only(track.layer), id))
            .collect();
        let mut others = near.filter(|&m| {
            let thing = self.world.thing(m);
            thing.kind == Kind::Copper && thing.net == self.net && thing.id != id && !joints.contains(&thing.id)
        });
        others.any(|m| {
            let thing = self.world.thing(m);
            let is_end = ends_of_new.iter().any(|e| e.item == thing.id);
            !is_end && thing.body(self.world.board()).copper.touches(&own)
        })
    }
}
