//! The way from a pad to a via of its own. An area that leaves the pad alone is still joined to it through that via, and
//! the pad needs no spokes then.

use std::sync::Arc;

use ecad_model::{Nm, Point, Track, Via};
use ecad_rules::{
    ItemId,
    shape::{Core, Outline, Part},
};

use super::{
    Starved,
    site::{REACH, Site},
};
use crate::{
    room::Room,
    route::ends,
    shape::Corners,
    tool::{Pen, Tool},
    world::World,
};

/// The track that joins a pad to the nearest via of its own, straight out of one of its sides. `Some(None)` where they
/// are joined already, and `None` where it has no such via or the way there isn't clear.
pub fn to_own_via(world: &Arc<World>, pad: &Starved) -> Option<Option<Track>> {
    let site = Site::new(world, pad)?;
    let is_own = |via: &&Via| {
        let hole = Outline::new(vec![Part::new(Core::Point(via.at), 0.0)]);
        via.net == site.net && via.pads.contains(site.layer) && site.copper.nearest(&hole, REACH as f64).is_some()
    };
    let mut own: Vec<&Via> = world.board().vias.iter().filter(is_own).collect();
    own.sort_by(|a, b| (a.at.distance(site.middle)).total_cmp(&b.at.distance(site.middle)));
    if is_joined(&site, &own) {
        return Some(None);
    }
    own.into_iter().find_map(|via| straight_to(&site, via.at)).map(Some)
}

/// Whether tracks lead from the pad to the middle of one of these vias, also by way of the pad beside it.
fn is_joined(site: &Site, own: &[&Via]) -> bool {
    let board = site.world.board();
    let layer = std::iter::once(site.layer).collect();
    let (middle, reach) = (site.middle, site.copper.bounds.max.distance(site.middle) as Nm + REACH);
    let things = site
        .world
        .near(middle, middle, reach, layer)
        .map(|n| site.world.thing(n));
    let mut others: Vec<(Option<(Point, Point)>, Outline)> = things
        .filter(|thing| thing.is_copper_of(site.net))
        .filter_map(|thing| {
            let ends = match thing.id {
                ItemId::Track(n) => Some(ends(board.tracks.get(n as usize)?)),
                ItemId::Pad(..) => None,
                _ => return None,
            };
            Some((ends, thing.body(board).copper.clone()))
        })
        .collect();
    let mut reached = vec![(None, site.copper.clone())];
    while let Some((ends, copper)) = reached.pop() {
        if own.iter().any(|via| copper.contains(via.at)) {
            return true;
        }
        let ends_in = |ends: &Option<(Point, Point)>, copper: &Outline| {
            ends.is_some_and(|(a, b)| copper.contains(a) || copper.contains(b))
        };
        let meets =
            |other: &mut (Option<(Point, Point)>, Outline)| ends_in(&other.0, &copper) || ends_in(&ends, &other.1);
        reached.extend(others.extract_if(.., meets));
    }
    false
}

/// The widest track with room there that is square to a side of the pad.
fn straight_to(site: &Site, via: Point) -> Option<Track> {
    let out = (via - site.middle).rotated(-site.angle);
    let beside = [Point::new(0, out.y), Point::new(out.x, 0)];
    let starts = beside.map(|beside| site.middle + beside.rotated(site.angle));
    let start = starts.into_iter().find(|&start| site.copper.contains(start))?;
    site.widths.iter().find_map(|&width| {
        let pen = Pen {
            net: site.net,
            width,
            layer: site.layer,
        };
        let mut room = Room::new(site.world.clone(), Tool::Track(pen), Corners::FortyFive);
        room.is_clear(start, via).then(|| pen.leg(start, via))
    })
}
