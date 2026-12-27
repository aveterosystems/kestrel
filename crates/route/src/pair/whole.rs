//! A whole differential pair with nobody at the pointer: from the two pads of its halves on one part to those on the
//! next, straight on one layer where that goes, and otherwise through two vias where it changes to the other side.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_connect::{Connectivity, ItemId as Joined};
use ecad_model::{LayerId, LayerSet, NetId, Nm, Point, TrackShape};
use ecad_rules::shape::pad_centre;

use super::PairRoute;
use super::widened::widened;
use crate::many::{Watch, world_with};
use crate::route::{Fixed, Laid, Options, Through};
use crate::world::World;

/// Both halves between two parts, as they were laid.
#[derive(Clone, Debug, PartialEq)]
pub struct Stretch {
    /// The places of the parts on the board.
    pub parts: [u32; 2],
    pub width: Nm,
    pub gap: Nm,
    /// How long the tracks of each half are, the positive one first.
    pub lengths: [Nm; 2],
    pub vias: usize,
}

/// New tracks and vias of a pair. Nothing of it is on the board yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WholePair {
    pub laid: Laid,
    pub stretches: Vec<Stretch>,
    /// Parts that both halves lead to, with no way for the two together.
    pub apart: Vec<[u32; 2]>,
}

/// Two parts whose pads of a pair are still to be joined.
struct Gap {
    parts: [u32; 2],
    pads: [Vec<PadAt>; 2],
}

#[derive(Clone, Copy, Debug)]
struct PadAt {
    at: Point,
    layers: LayerSet,
}

/// How far the halves may be from each other on a part for it to be an end of the pair.
const SIDE_BY_SIDE: f64 = 3_000_000.0;
/// How near a pad the pointer has to be, which is on its middle here.
const REACH: Nm = 100_000;
/// How far from the pads the vias are tried, the usual places first, and in how many directions.
const VIAS_AT: [f64; 3] = [1_200_000.0, 2_000_000.0, 3_500_000.0];
const DIRECTIONS: usize = 8;
/// So many places for vias near the start are followed to the end, and from so many pads.
const STARTS: usize = 4;
const PADS_THROUGH: usize = 4;
/// The share of its usual width that a pair has at the pads, as those of fine pitch leave no more room.
const WIDTHS: [f64; 3] = [1.0, 0.6, 0.4];

/// Lays both halves of a pair together, `positive` being the first, wherever both lead from one part to another. What
/// joins pads of one part, or leads to a pad of one half alone, is left for its net. Only the outer layers are used, as
/// the width and gap of a net class are those for them.
pub fn route_pair(world: &Arc<World>, nets: [NetId; 2], layers: &[LayerId], watch: Watch) -> WholePair {
    let mut world = world.clone();
    let mut whole = WholePair::default();
    let mut tried = BTreeSet::new();
    while !watch.is_stopped()
        && let Some(gap) = next_gap(&world, nets, &tried)
    {
        tried.insert(gap.parts);
        let Some(route) = best_way(&world, &gap, &outer(&world, layers), watch) else {
            whole.apart.push(gap.parts);
            continue;
        };
        let (width, gap_between) = usual_sizes(&world, nets, &gap, &route);
        let laid = widened(&world, route.laid(), nets, width);
        whole.stretches.push(Stretch {
            parts: gap.parts,
            width,
            gap: gap_between,
            lengths: nets.map(|net| length(&laid, net)),
            vias: laid.vias.len(),
        });
        world = world_with(&world, &laid);
        whole.laid.tracks.extend(laid.tracks);
        whole.laid.vias.extend(laid.vias);
    }
    whole
}

/// The outer copper layers among those that may be used, the top one first.
fn outer(world: &World, layers: &[LayerId]) -> Vec<LayerId> {
    let copper: Vec<LayerId> = world.board().copper().collect();
    let mut outer: Vec<LayerId> = [copper.first(), copper.last()].into_iter().flatten().copied().collect();
    outer.dedup();
    outer.retain(|layer| layers.is_empty() || layers.contains(layer));
    outer
}

/// The nearest two parts with pads of both nets that neither net joins yet, `tried` counting as joined. The pads of one
/// part count as one, so a pair goes from part to part as it does through a protection device.
fn next_gap(world: &World, nets: [NetId; 2], tried: &BTreeSet<[u32; 2]>) -> Option<Gap> {
    let parts = 0..world.board().footprints.len() as u32;
    let ends: Vec<(u32, Vec<PadAt>)> = parts
        .filter_map(|part| Some((part, pads_beside(world, part, nets)?)))
        .collect();
    let joined = Connectivity::new(world.board());
    let groups = nets.map(|net| groups(&joined, net, tried));
    let is_joined = |a: u32, b: u32| {
        let together = |group: &BTreeSet<u32>| group.contains(&a) && group.contains(&b);
        groups.iter().any(|groups| groups.iter().any(together))
    };
    let far = |a: &[PadAt], b: &[PadAt]| {
        let all = a.iter().flat_map(|a| b.iter().map(|b| a.at.distance(b.at)));
        all.fold(f64::INFINITY, f64::min)
    };
    let two = ends
        .iter()
        .enumerate()
        .flat_map(|(n, a)| ends[n + 1..].iter().map(move |b| (a, b)));
    let open = two.filter(|(a, b)| !is_joined(a.0, b.0));
    let (from, to) = open.min_by(|(a, b), (c, d)| far(&a.1, &b.1).total_cmp(&far(&c.1, &d.1)))?;
    Some(Gap {
        parts: [from.0, to.0],
        pads: [from.1.clone(), to.1.clone()],
    })
}

/// The parts that a net joins by copper, or that were tried, in groups.
fn groups(joined: &Connectivity, net: NetId, tried: &BTreeSet<[u32; 2]>) -> Vec<BTreeSet<u32>> {
    let part = |item: Joined| match item {
        Joined::Pad { footprint, .. } => Some(footprint as u32),
        _ => None,
    };
    let clusters = joined
        .clusters(net)
        .map(|items| items.into_iter().filter_map(part).collect());
    let tried = tried.iter().map(|parts| parts.iter().copied().collect());
    clusters.chain(tried).fold(
        Vec::new(),
        |mut groups: Vec<BTreeSet<u32>>, mut group: BTreeSet<u32>| {
            groups.retain_mut(|other| {
                let is_apart = group.is_disjoint(other);
                if !is_apart {
                    group.append(other);
                }
                is_apart
            });
            groups.push(group);
            groups
        },
    )
}

/// The pads of both nets on a part, each with one of the other net beside it. `None` when there are none.
fn pads_beside(world: &World, part: u32, nets: [NetId; 2]) -> Option<Vec<PadAt>> {
    let footprint = world.board().footprints.get(part as usize)?;
    let of = |net: NetId| {
        let pads = footprint.pads.iter().filter(move |pad| pad.net == net);
        pads.map(|pad| PadAt {
            at: pad_centre(pad, &footprint.place),
            layers: pad.layers,
        })
    };
    let [one, other] = nets.map(|net| of(net).collect::<Vec<_>>());
    let near = |pads: &[PadAt], others: &[PadAt]| -> Vec<PadAt> {
        let is_near = |pad: &&PadAt| others.iter().any(|other| other.at.distance(pad.at) < SIDE_BY_SIDE);
        pads.iter().filter(is_near).copied().collect()
    };
    let mut found = near(&one, &other);
    found.extend(near(&other, &one));
    (!found.is_empty()).then_some(found)
}

/// The shortest way that all of the pair fits on, with halves as alike as can be. It is narrower than its nets ask for
/// only where it has no way otherwise.
fn best_way(world: &Arc<World>, gap: &Gap, outer: &[LayerId], watch: Watch) -> Option<PairRoute> {
    let [from, to] = &gap.pads;
    let ends = |layer: LayerId, other: LayerId| {
        let on = |pads: &[PadAt], layer| pads.iter().filter(|pad| pad.layers.contains(layer)).copied().collect();
        (on(from, layer), on(to, other))
    };
    let direct = |share: f64| {
        let ways = outer.iter().flat_map(|&layer| {
            let (from, to): (Vec<PadAt>, Vec<PadAt>) = ends(layer, layer);
            from.into_iter()
                .flat_map(move |a| to.clone().into_iter().map(move |b| (layer, a, b)))
        });
        let ways = ways.take_while(|_| !watch.is_stopped());
        let routes = ways.filter_map(|(layer, a, b)| Try { world, layer, share }.lay(a.at, &[], b.at));
        shortest(routes)
    };
    let through = |share: f64| {
        let changes = outer
            .iter()
            .flat_map(|&first| outer.iter().map(move |&last| (first, last)));
        let mut ways: Vec<(LayerId, LayerId, PadAt, PadAt)> = Vec::new();
        for (first, last) in changes {
            let (from, to): (Vec<PadAt>, Vec<PadAt>) = ends(first, last);
            ways.extend(from.iter().flat_map(|a| to.iter().map(move |b| (first, last, *a, *b))));
        }
        ways.sort_by(|a, b| a.2.at.distance(a.3.at).total_cmp(&b.2.at.distance(b.3.at)));
        ways.into_iter().take(PADS_THROUGH).find_map(|(layer, last, a, b)| {
            let other = outer.iter().copied().find(|&other| other != layer)?;
            let one = Try { world, layer, share };
            (!watch.is_stopped()).then(|| one.through(a.at, b.at, other, last))?
        })
    };
    // Narrow on one side is better than two holes in each half and a cut in the plane below.
    let shares = || WIDTHS.into_iter();
    shares().find_map(direct).or_else(|| shares().find_map(through))
}

/// One way to lay a pair: the layer it starts on, and the share of its usual width.
struct Try<'a> {
    world: &'a Arc<World>,
    layer: LayerId,
    share: f64,
}

impl Try<'_> {
    /// From a pad of either half to one on the next part, with changes of layer at places on the way.
    fn lay(&self, from: Point, changes: &[(Point, LayerId)], to: Point) -> Option<PairRoute> {
        let mut route = self.go(from, changes)?;
        route.move_to(to);
        (route.fix() == Fixed::Arrived).then_some(route)
    }

    /// As far as the last change of layer.
    fn go(&self, from: Point, changes: &[(Point, LayerId)]) -> Option<PairRoute> {
        let options = Options {
            reach: REACH,
            ..Options::on(self.layer)
        };
        let mut route = PairRoute::start(self.world.clone(), from, options).ok()?;
        if self.share < 1.0 {
            // As far from middle to middle as wide ones are, so that they can get wider later.
            let (width, gap) = route.sizes();
            let narrow = (width as f64 * self.share) as Nm;
            route.set_sizes(Some(narrow), Some(gap + width - narrow));
        }
        for &(at, layer) in changes {
            route.move_to(at);
            route.change_layer(layer, Through::All);
            if route.fix() != Fixed::GoesOn || route.layer() != layer {
                return None;
            }
        }
        (route.layer() == changes.last().map_or(self.layer, |change| change.1)).then_some(route)
    }

    /// Down to the other side near the start, and up again near the end if its pads are on the first side.
    fn through(&self, from: Point, to: Point, other: LayerId, last: LayerId) -> Option<PairRoute> {
        let mut starts = around(from, to);
        starts.retain(|&at| self.go(from, &[(at, other)]).is_some());
        starts.truncate(STARTS);
        let ways = starts.into_iter().flat_map(|start| {
            let ends = match last == other {
                true => vec![None],
                false => around(to, from).into_iter().map(Some).collect(),
            };
            ends.into_iter().map(move |end| (start, end))
        });
        let mut routes = ways.filter_map(|(start, end)| {
            let mut changes = vec![(start, other)];
            changes.extend(end.map(|end| (end, last)));
            self.lay(from, &changes, to)
        });
        // The nearest places come first, and one that fits will do.
        routes.next()
    }
}

/// Places round one that may take vias, those towards `goal` first.
fn around(at: Point, goal: Point) -> Vec<Point> {
    let turns = (0..DIRECTIONS).map(|n| n as f64 * std::f64::consts::TAU / DIRECTIONS as f64);
    let mut all: Vec<Point> = turns
        .flat_map(|turn| VIAS_AT.map(|far| at + Point::new((far * turn.cos()) as Nm, (far * turn.sin()) as Nm)))
        .collect();
    all.sort_by(|a, b| a.distance(goal).total_cmp(&b.distance(goal)));
    all
}

/// The one with the least track, where a difference between the halves counts as much as a detour of both.
fn shortest(routes: impl Iterator<Item = PairRoute>) -> Option<PairRoute> {
    let cost = |route: &PairRoute| {
        let laid = route.laid();
        let [one, other] = route.nets().map(|net| length(&laid, net));
        one + other + 2 * (one - other).abs()
    };
    routes
        .map(|route| (cost(&route), route))
        .min_by_key(|(cost, _)| *cost)
        .map(|(_, route)| route)
}

/// The width and gap that the rules ask for on the layer that a route starts on.
fn usual_sizes(world: &Arc<World>, nets: [NetId; 2], gap: &Gap, route: &PairRoute) -> (Nm, Nm) {
    let first = route.laid().tracks.first().map_or(route.layer(), |track| track.layer);
    super::sizes(world, nets, first, gap.pads[0][0].at, &Options::on(first))
}

fn length(laid: &Laid, net: NetId) -> Nm {
    let of = laid.tracks.iter().filter(|track| track.net == net);
    let long = of.map(|track| match track.shape {
        TrackShape::Line { start, end } => start.distance(end),
        TrackShape::Arc(arc) => arc.length(),
    });
    long.sum::<f64>().round() as Nm
}
