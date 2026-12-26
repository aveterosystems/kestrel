//! What a layer change passes on its way: the planes, and the ground vias around it that join them.

use std::collections::HashMap;

use ecad_model::{Board, LayerId, NetId, Nm, Point};

use super::areas::{Areas, WAYS};
use super::changes::Change;
use super::edge::Edge;
use super::holes::{Hole, holes, outside};
use super::planes::{Barrel, End, Gap, Meets, Planes};
use super::room::with_room;
use crate::impedance::Stackup;
use crate::outline::pieces;

/// Copper further from a via than this is no plane to it.
const SIGHT: Nm = 1_500_000;
/// A plane is seen in at least this many of the 32 ways from a via.
const WHOLE: usize = 24;
/// With fewer than this there is nothing worth calling a plane.
const SOME: usize = 8;
/// Of the ground vias that the edge feels, only the nearest ones are followed.
const MOST_GROUNDS: usize = 80;

/// Openings are told apart in steps, in nanometres, as each kind of via is worked out once: fine ones for
/// the signal's own, and rough ones for ground vias that pass through a plane.
const OWN_STEP: f64 = 10e3;
const OTHER_STEP: f64 = 50e3;

/// Why the power lost at a layer change is not known.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unknown {
    /// The signal has no plane to run over beside the via.
    NoPlane,
    /// The plane on this layer ends or is split beside the via.
    Broken(LayerId),
    /// The current has to go between the planes of two nets, by way of capacitors. The lower net comes first.
    OtherNet(NetId, NetId),
    /// The edge is quicker than what this was checked for.
    TooQuick,
    /// The holes stand too close together, or the figures are beyond what can be worked out.
    OutOfReach,
}

/// The planes of a board, and every hole that may join them.
pub struct Returns<'a> {
    board: &'a Board,
    copper: Vec<LayerId>,
    areas: Areas,
    holes: HashMap<NetId, Vec<Hole>>,
    /// Straight pieces of the edge of the board.
    edges: Vec<[Point; 2]>,
}

/// What a via sees on one layer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Seen {
    Nothing,
    Broken,
    /// A plane, and how far off its copper begins, in nanometres.
    Plane(NetId, f64),
}

/// The planes that a signal certainly crosses, and those it crosses at most. A track on an inner layer
/// uses the planes on both sides of it, and how much of the current is in each is not worked out. The
/// truth lies between the two.
pub struct Crossed {
    /// `None` where the return current can stay on one plane.
    pub least: Option<Planes>,
    pub most: Option<Planes>,
    /// The layers of the planes in `most`, from the top.
    pub layers: Vec<LayerId>,
}

impl Crossed {
    /// With no more than so many of the nearest ground vias.
    pub fn with_few_grounds(&self, count: usize) -> Self {
        let few = |planes: &Option<Planes>| {
            let mut planes = planes.clone()?;
            planes.barrels.truncate(planes.signals + count);
            Some(planes)
        };
        Self {
            least: few(&self.least),
            most: few(&self.most),
            layers: self.layers.clone(),
        }
    }
}

impl<'a> Returns<'a> {
    pub fn new(board: &'a Board) -> Self {
        let copper: Vec<LayerId> = board.copper().collect();
        Self {
            areas: Areas::new(board),
            holes: holes(board, &copper),
            edges: pieces(board),
            board,
            copper,
        }
    }

    /// The planes and the ground vias that a layer change meets.
    pub fn crossed(&self, change: &Change, stackup: &Stackup, edge: Edge) -> Result<Crossed, Unknown> {
        let at = self.board.vias[*change.vias.first().ok_or(Unknown::OutOfReach)?].at;
        let [from, to] = change
            .layers
            .map(|l| self.copper.iter().position(|&c| c == l).unwrap_or(0));
        let seen: Vec<Seen> = self.copper.iter().map(|&layer| self.seen(layer, at)).collect();
        let is_there = |&layer: &usize| seen[layer] != Seen::Nothing;
        let inner: Vec<usize> = (from + 1..to).filter(is_there).collect();
        let above = (0..from).rev().find(is_there);
        let below = (to + 1..seen.len()).find(is_there);
        let whole: Vec<usize> = above.into_iter().chain(inner.iter().copied()).chain(below).collect();
        if inner.is_empty() && (above.is_none() || below.is_none()) {
            return Err(Unknown::NoPlane);
        }
        if let Some(&layer) = whole.iter().find(|&&l| seen[l] == Seen::Broken) {
            return Err(Unknown::Broken(self.copper[layer]));
        }
        let ground = one_net(&seen, above, &inner, below)?;
        let stack = |layers: &[usize]| -> Result<Option<Planes>, Unknown> {
            if layers.len() < 2 {
                return Ok(None);
            }
            self.planes(change, layers, &seen, ground, stackup, edge).map(Some)
        };
        Ok(Crossed {
            least: stack(&inner)?,
            most: stack(&whole)?,
            layers: whole.iter().map(|&layer| self.copper[layer]).collect(),
        })
    }

    fn seen(&self, layer: LayerId, at: Point) -> Seen {
        if let Some(net) = self.areas.at(layer, at) {
            // The signal's own copper, or a via that was put into a plane after it was filled.
            return if net == NetId::NONE {
                Seen::Nothing
            } else {
                Seen::Broken
            };
        }
        let around = self.areas.around(layer, at, SIGHT);
        let mut ways: HashMap<NetId, Vec<f64>> = HashMap::new();
        for (way, net) in around.into_iter().flatten() {
            ways.entry(net).or_default().push(way);
        }
        let Some((net, mut found)) = ways.into_iter().max_by_key(|(net, ways)| (ways.len(), *net)) else {
            return Seen::Nothing;
        };
        found.sort_by(f64::total_cmp);
        let others = around.iter().flatten().filter(|(_, n)| *n != net).count();
        match found.len() + others {
            all if all < SOME => Seen::Nothing,
            _ if found.len() < WHOLE || others > WAYS / 8 => Seen::Broken,
            _ => Seen::Plane(net, found[found.len() / 2]),
        }
    }

    /// The layers of some planes, with the vias of a change and the ground vias around them.
    fn planes(
        &self,
        change: &Change,
        layers: &[usize],
        seen: &[Seen],
        ground: NetId,
        stackup: &Stackup,
        edge: Edge,
    ) -> Result<Planes, Unknown> {
        let gap = |pair: &[usize]| {
            let (height, permittivity) = stackup.between(self.copper[pair[0]], self.copper[pair[1]])?;
            Some(Gap { height, permittivity })
        };
        let gaps: Option<Vec<Gap>> = layers.windows(2).map(gap).collect();
        let gaps = gaps.ok_or(Unknown::OutOfReach)?;
        let reach = gaps.iter().map(|g| edge.reach(g.permittivity)).fold(0.0, f64::max);
        let origin = self.board.vias[change.vias[0]].at;
        let mut barrels = Vec::new();
        for &via in &change.vias {
            let via = &self.board.vias[via];
            let opening = layers
                .iter()
                .filter_map(|&l| self.opening(l, via.at, via.size as f64 / 2.0, OWN_STEP))
                .fold(f64::INFINITY, f64::min);
            barrels.push(Barrel {
                at: metres(via.at, origin),
                radius: outside(via.drill),
                opening: opening * 1e-9,
                meets: vec![Meets::Open; layers.len()],
            });
        }
        let end = self.end(origin, reach);
        let grounds = self.grounds(change, layers, seen, ground, reach * 1e9);
        Ok(Planes {
            gaps,
            signals: change.vias.len(),
            barrels: with_room(barrels, grounds, end),
            end,
        })
    }

    /// Where the board ends, if that is within so many metres. It must run straight for at least as far
    /// as it is off, to either side, as only a long one is like a mirror.
    // shortcut: one edge, so a via in a corner is seen as by one side of it, until a finding there matters.
    fn end(&self, origin: Point, reach: f64) -> Option<End> {
        let off = |edge: &[Point; 2]| {
            let [a, b] = edge.map(|p| metres(p, origin));
            let angle = (b[1] - a[1]).atan2(b[0] - a[0]);
            let end = End { at: a, angle };
            let (sin, cos) = angle.sin_cos();
            let along = |p: [f64; 2]| p[0] * cos + p[1] * sin;
            let far = end.from([0.0; 2]).abs();
            (far < reach && along(a) <= -far && along(b) >= far).then_some((far, end))
        };
        let ends = self.edges.iter().filter_map(off);
        ends.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, end)| end)
    }

    /// How far off the copper of a layer begins around a pad, half way through all that is seen of it.
    fn opening(&self, layer: usize, at: Point, ring: f64, step: f64) -> Option<f64> {
        let around = self.areas.around(self.copper[layer], at, SIGHT + ring as Nm);
        let mut ways: Vec<f64> = around.iter().flatten().map(|(way, _)| *way).collect();
        ways.sort_by(f64::total_cmp);
        ways.get(ways.len() / 2).map(|way| (way / step).round() * step)
    }

    /// The nearest holes that join at least two of the planes, up to some nanometres away.
    fn grounds(&self, change: &Change, layers: &[usize], seen: &[Seen], ground: NetId, reach: f64) -> Vec<Barrel> {
        let origin = self.board.vias[change.vias[0]].at;
        let away = |at: Point| {
            let ways = change.vias.iter().map(|&v| self.board.vias[v].at.distance(at));
            ways.fold(f64::INFINITY, f64::min)
        };
        let holes = self.holes.get(&ground).into_iter().flatten();
        let mut near: Vec<(f64, &Hole)> = holes.map(|h| (away(h.at), h)).filter(|(way, _)| *way < reach).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let barrel = |(_, hole): (f64, &Hole)| {
            let meets = layers.iter().map(|&layer| self.meets(hole, layer, seen[layer], ground));
            let meets: Vec<Meets> = meets.collect();
            let joined = meets.iter().filter(|m| **m == Meets::Joined).count();
            let passed = layers.iter().zip(&meets).filter(|(_, m)| **m == Meets::Open);
            let openings = passed.map(|(&layer, _)| {
                self.opening(layer, hole.at, hole.ring, OTHER_STEP)
                    .unwrap_or(hole.ring + SIGHT as f64)
            });
            let opening = openings.fold(hole.ring + SIGHT as f64, f64::min) * 1e-9;
            (joined >= 2).then(|| Barrel {
                at: metres(hole.at, origin),
                radius: hole.radius,
                opening,
                meets,
            })
        };
        near.into_iter().filter_map(barrel).take(MOST_GROUNDS).collect()
    }

    /// What a hole of the ground net does at a plane.
    fn meets(&self, hole: &Hole, layer: usize, plane: Seen, ground: NetId) -> Meets {
        if !(hole.span[0]..=hole.span[1]).contains(&layer) {
            return Meets::Absent;
        }
        let id = self.copper[layer];
        let is_ground = matches!(plane, Seen::Plane(net, _) if net == ground);
        let reached = || {
            let around = self.areas.around(id, hole.at, SIGHT);
            let spokes = around
                .iter()
                .flatten()
                .filter(|(way, net)| *net == ground && *way <= hole.ring);
            spokes.count() > 0
        };
        match is_ground && (self.areas.at(id, hole.at) == Some(ground) || reached()) {
            true => Meets::Joined,
            false => Meets::Open,
        }
    }
}

/// The net of the planes that a track runs beside, on either of its layers.
fn one_net(seen: &[Seen], above: Option<usize>, inner: &[usize], below: Option<usize>) -> Result<NetId, Unknown> {
    let used = above
        .into_iter()
        .chain(inner.first().copied())
        .chain(inner.last().copied())
        .chain(below);
    let mut nets = used.filter_map(|layer| match seen[layer] {
        Seen::Plane(net, _) => Some(net),
        _ => None,
    });
    let ground = nets.next().ok_or(Unknown::NoPlane)?;
    match nets.find(|&net| net != ground) {
        Some(other) => Err(Unknown::OtherNet(ground.min(other), ground.max(other))),
        None => Ok(ground),
    }
}

fn metres(at: Point, origin: Point) -> [f64; 2] {
    [(at.x - origin.x) as f64 * 1e-9, (at.y - origin.y) as f64 * 1e-9]
}
