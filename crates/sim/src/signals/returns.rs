//! What a layer change passes on its way: the planes, and the ground vias around it that join them.

use std::collections::HashMap;

use ecad_model::{Board, LayerId, NetId, Nm, PadKind, Point};

use super::areas::{Areas, WAYS};
use super::changes::Change;
use super::planes::{Barrel, Gap, Meets, Planes};
use crate::copper::pad_centre;
use crate::impedance::Stackup;

/// Copper further from a via than this is no plane to it.
const SIGHT: Nm = 1_500_000;
/// A plane is seen in at least this many of the 32 ways from a via.
const WHOLE: usize = 24;
/// With fewer than this there is nothing worth calling a plane.
const SOME: usize = 8;
/// Of the plating in a hole, in metres. IPC-6012 class 2 averages this.
const PLATING: f64 = 20e-6;
/// Ground vias further off than this, in nanometres, are left out.
const REACH: f64 = 10e6;
/// The nearest ones do nearly all of the work.
const MOST_GROUNDS: usize = 12;

/// Why the power lost at a layer change is not known.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unknown {
    /// The signal has no plane to run over beside the via.
    NoPlane,
    /// The plane on this layer ends or is split beside the via.
    Broken(LayerId),
    /// The current has to go from the plane of one net to that of another, by way of capacitors.
    OtherNet(NetId, NetId),
    /// The holes stand too close together, or the figures are beyond what can be worked out.
    OutOfReach,
}

/// A hole that joins layers.
struct Hole {
    at: Point,
    /// Of the outside of its barrel, in metres.
    radius: f64,
    /// Of its pad, in nanometres.
    ring: f64,
    span: [usize; 2],
}

/// The planes of a board, and every hole that may join them.
pub struct Returns<'a> {
    board: &'a Board,
    copper: Vec<LayerId>,
    areas: Areas,
    holes: HashMap<NetId, Vec<Hole>>,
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
}

impl<'a> Returns<'a> {
    pub fn new(board: &'a Board) -> Self {
        let copper: Vec<LayerId> = board.copper().collect();
        let place = |layer| copper.iter().position(|&c| c == layer).unwrap_or(0);
        let mut holes: HashMap<NetId, Vec<Hole>> = HashMap::new();
        for via in board.vias.iter() {
            holes.entry(via.net).or_default().push(Hole {
                at: via.at,
                radius: outside(via.drill),
                ring: via.size as f64 / 2.0,
                span: [place(via.span.0), place(via.span.1)],
            });
        }
        for part in board.footprints.iter() {
            for pad in part.pads.iter().filter(|p| p.kind == PadKind::Through) {
                let Some((wide, high)) = pad.drill else { continue };
                holes.entry(pad.net).or_default().push(Hole {
                    at: pad_centre(part, pad),
                    radius: outside(wide.min(high)),
                    ring: pad.size.0.min(pad.size.1) as f64 / 2.0,
                    span: [0, copper.len().saturating_sub(1)],
                });
            }
        }
        Self {
            areas: Areas::new(board),
            board,
            copper,
            holes,
        }
    }

    /// The planes and the ground vias that a layer change meets.
    pub fn crossed(&self, change: &Change, stackup: &Stackup) -> Result<Crossed, Unknown> {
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
            self.planes(change, layers, &seen, ground, stackup).map(Some)
        };
        Ok(Crossed {
            least: stack(&inner)?,
            most: stack(&whole)?,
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
    ) -> Result<Planes, Unknown> {
        let gap = |pair: &[usize]| {
            let (height, permittivity) = stackup.between(self.copper[pair[0]], self.copper[pair[1]])?;
            Some(Gap { height, permittivity })
        };
        let gaps: Option<Vec<Gap>> = layers.windows(2).map(gap).collect();
        let origin = self.board.vias[change.vias[0]].at;
        let mut barrels = Vec::new();
        for &via in &change.vias {
            let via = &self.board.vias[via];
            let opening = layers
                .iter()
                .filter_map(|&l| self.opening(l, via.at, via.size as f64 / 2.0))
                .fold(f64::INFINITY, f64::min);
            barrels.push(Barrel {
                at: metres(via.at, origin),
                radius: outside(via.drill),
                opening: opening * 1e-9,
                meets: vec![Meets::Open; layers.len()],
            });
        }
        barrels.extend(self.grounds(change, layers, seen, ground, origin));
        Ok(Planes {
            gaps: gaps.ok_or(Unknown::OutOfReach)?,
            signals: change.vias.len(),
            barrels,
        })
    }

    /// How far off the copper of a layer begins around a pad, half way through all that is seen of it.
    fn opening(&self, layer: usize, at: Point, ring: f64) -> Option<f64> {
        let around = self.areas.around(self.copper[layer], at, SIGHT + ring as Nm);
        let mut ways: Vec<f64> = around.iter().flatten().map(|(way, _)| *way).collect();
        ways.sort_by(f64::total_cmp);
        // To the micrometre, so that openings drawn alike count as alike.
        ways.get(ways.len() / 2).map(|way| (way / 1e3).round() * 1e3)
    }

    /// The nearest holes that join at least two of the planes.
    fn grounds(&self, change: &Change, layers: &[usize], seen: &[Seen], ground: NetId, origin: Point) -> Vec<Barrel> {
        let away = |at: Point| {
            let ways = change.vias.iter().map(|&v| self.board.vias[v].at.distance(at));
            ways.fold(f64::INFINITY, f64::min)
        };
        let holes = self.holes.get(&ground).into_iter().flatten();
        let mut near: Vec<(f64, &Hole)> = holes.map(|h| (away(h.at), h)).filter(|(way, _)| *way < REACH).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let barrel = |(_, hole): (f64, &Hole)| {
            let meets = layers.iter().map(|&layer| self.meets(hole, layer, seen[layer], ground));
            let meets: Vec<Meets> = meets.collect();
            let joined = meets.iter().filter(|m| **m == Meets::Joined).count();
            let passed = layers.iter().zip(&meets).filter(|(_, m)| **m == Meets::Open);
            let openings = passed.map(|(&layer, _)| {
                self.opening(layer, hole.at, hole.ring)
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
        Some(other) => Err(Unknown::OtherNet(ground, other)),
        None => Ok(ground),
    }
}

/// The outer radius of the barrel in a hole, in metres. The drill is the finished hole, as in KiCad.
fn outside(drill: Nm) -> f64 {
    drill as f64 / 2.0 * 1e-9 + PLATING
}

fn metres(at: Point, origin: Point) -> [f64; 2] {
    [(at.x - origin.x) as f64 * 1e-9, (at.y - origin.y) as f64 * 1e-9]
}
