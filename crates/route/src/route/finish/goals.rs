//! What a route could finish at.

use std::collections::HashSet;

use ecad_connect::{Connectivity, ItemId as Copper};
use ecad_model::Point;
use ecad_rules::{ItemId, shape};

use crate::route::Route;
use crate::route::spot::{Look, Spot, find, on_track, only};
use crate::shape::Corners;

/// How many things are tried, the nearest first.
const MOST_GOALS: usize = 6;

impl Route {
    /// Where the net is still open: the ends of its missing connections that the start is not joined to.
    pub fn targets(&self, connected: &Connectivity) -> Vec<Point> {
        let own = self.origin.item.and_then(|item| copper_of(item, self.origin.at, self));
        let joined: HashSet<Copper> = own.into_iter().flat_map(|own| connected.cluster_of(own)).collect();
        let ends = connected.lines_of(self.pen.net).flat_map(|line| [line.from, line.to]);
        let mut places: Vec<Point> = ends
            .filter(|end| !joined.contains(&end.item))
            .map(|end| end.at)
            .collect();
        places.sort_unstable();
        places.dedup();
        places
    }

    /// The nearest things of the net that the start is not joined to.
    pub(super) fn goals(&self, connected: &Connectivity) -> Vec<Spot> {
        let start = self.start_of_head();
        let own = self.origin.item.and_then(|item| copper_of(item, self.origin.at, self));
        let others = connected
            .clusters(self.pen.net)
            .filter(|cluster| own.is_none_or(|own| !cluster.contains(&own)));
        let mut goals: Vec<Spot> = others.flatten().filter_map(|id| self.spot_on(id, start)).collect();
        let corners = Corners::FortyFive;
        let is_elsewhere = |spot: &Spot| !spot.layers.contains(self.pen.layer);
        goals.sort_by(|a, b| {
            let left = |spot: &Spot| corners.distance(start, spot.at) * if is_elsewhere(spot) { 1.5 } else { 1.0 };
            left(a).total_cmp(&left(b))
        });
        goals.dedup_by_key(|spot| (spot.at, spot.layers));
        goals.truncate(MOST_GOALS);
        goals
    }

    /// Where a thing is met when coming from `from`.
    fn spot_on(&self, id: Copper, from: Point) -> Option<Spot> {
        let board = self.world.board();
        let find = |at, layers| {
            let net = Some(self.pen.net);
            let look = Look {
                at,
                reach: 0,
                layers,
                net,
            };
            find(&self.world, look)
        };
        match id {
            Copper::Track(n) => {
                let track = board.tracks.get(n)?;
                find(on_track(track, from), only(track.layer))
            }
            Copper::Via(n) => find(board.vias.get(n)?.at, board.vias[n].pads),
            Copper::Pad { footprint, pad } => {
                let f = board.footprints.get(footprint)?;
                let p = f.pads.get(pad)?;
                p.looks(p.layers)
                    .find_map(|(layers, look)| find(shape::pad_centre(&look, &f.place), layers))
            }
            _ => None,
        }
    }
}

fn copper_of(item: ItemId, at: Point, route: &Route) -> Option<Copper> {
    Some(match item {
        ItemId::Track(n) => Copper::Track(n as usize),
        ItemId::Via(n) => Copper::Via(n as usize),
        ItemId::Pad(footprint, pad) => Copper::Pad {
            footprint: footprint as usize,
            pad: pad as usize,
        },
        ItemId::Shape(n) => Copper::Shape(n as usize),
        ItemId::Zone(_) => {
            let pour = route.world.pour_at(at, route.origin.layers, Some(route.pen.net))?;
            Copper::Fill {
                zone: pour.zone as usize,
                fill: pour.fill as usize,
            }
        }
        _ => return None,
    })
}
