//! Small parts that half a turn on the spot would serve better: the shortest tree through the pads of each net they are
//! on gets shorter. Ground is left out, as an area or a via joins it on either side.

use std::collections::{BTreeMap, BTreeSet};

use ecad_model::{Board, MM, NetId, Nm, Point};
use ecad_nets::is_ground;
use ecad_rules::shape::pad_centre;

use super::{Fault, Unfinished};

/// What a turn has to save at least. Less may be wanted for the way out of a pad.
const LEAST: Nm = MM * 9 / 10;

pub(super) fn find(board: &Board, is_placed: &impl Fn(usize) -> bool) -> Vec<Unfinished> {
    let pads = Pads::new(board, is_placed);
    let mut best: BTreeMap<usize, Nm> = BTreeMap::new();
    for part in pads.small.keys() {
        // Equal neighbours, such as capacitors side by side, turn together or not at all.
        for group in [BTreeSet::from([*part]), pads.alike(*part)] {
            let each = pads.saved(&group) / group.len() as Nm;
            if each > LEAST {
                for one in group {
                    let now = best.entry(one).or_default();
                    *now = each.max(*now);
                }
            }
        }
    }
    let mut found: Vec<_> = best.into_iter().collect();
    found.sort_by_key(|(part, saves)| (-saves, *part));
    let told = |(part, saves)| Unfinished {
        what: Fault::Turned { part, saves },
        at: pads.small[&part].middle,
    };
    found.into_iter().map(told).collect()
}

struct Small {
    nets: [NetId; 2],
    middle: Point,
    /// From one pad to the other.
    long: f64,
}

struct Pads {
    /// The pads of each net with their parts, without ground.
    on: BTreeMap<NetId, Vec<(usize, Point)>>,
    /// The parts with two pads that may be turned.
    small: BTreeMap<usize, Small>,
}

impl Pads {
    fn new(board: &Board, is_placed: &impl Fn(usize) -> bool) -> Self {
        let mut on: BTreeMap<NetId, Vec<(usize, Point)>> = BTreeMap::new();
        let mut small = BTreeMap::new();
        for (n, part) in board.footprints.iter().enumerate().filter(|(n, _)| is_placed(*n)) {
            for pad in part.pads.iter().filter(|pad| joins(board, pad.net)) {
                on.entry(pad.net).or_default().push((n, pad_centre(pad, &part.place)));
            }
            let [a, b] = &part.pads[..] else { continue };
            if part.locked || a.net == b.net {
                continue;
            }
            let [from, to] = [a, b].map(|pad| pad_centre(pad, &part.place));
            let its = Small {
                nets: [a.net, b.net],
                middle: Point::new(i64::midpoint(from.x, to.x), i64::midpoint(from.y, to.y)),
                long: from.distance(to),
            };
            small.insert(n, its);
        }
        Self { on, small }
    }

    /// The part, and those on the same two nets beside it.
    fn alike(&self, part: usize) -> BTreeSet<usize> {
        let own = &self.small[&part];
        let is_alike = |other: &Small| {
            let has_its_nets = other.nets == own.nets || other.nets == [own.nets[1], own.nets[0]];
            has_its_nets && own.middle.distance(other.middle) < 3.0 * own.long.max(MM as f64)
        };
        let all = self.small.iter().filter(|(_, other)| is_alike(other));
        all.map(|(n, _)| *n).collect()
    }

    /// How much shorter the nets of these parts are once each has turned on its place.
    fn saved(&self, group: &BTreeSet<usize>) -> Nm {
        let nets: BTreeSet<NetId> = group.iter().flat_map(|n| self.small[n].nets).collect();
        let pads = nets.iter().filter_map(|net| self.on.get(net));
        let saved = pads.map(|pads| {
            let now: Vec<Point> = pads.iter().map(|(_, at)| *at).collect();
            let then = pads.iter().map(|(part, at)| match group.contains(part) {
                true => {
                    let middle = self.small[part].middle;
                    Point::new(2 * middle.x - at.x, 2 * middle.y - at.y)
                }
                false => *at,
            });
            tree(&now) - tree(&then.collect::<Vec<_>>())
        });
        saved.sum::<f64>() as Nm
    }
}

fn joins(board: &Board, net: NetId) -> bool {
    let name = board.nets.get(net.0 as usize).map(|net| &*net.name);
    net != NetId::NONE && !name.is_none_or(is_ground)
}

/// The length of the shortest tree through places, by Prim's algorithm.
fn tree(places: &[Point]) -> f64 {
    let Some((first, rest)) = places.split_first() else {
        return 0.0;
    };
    let mut left: Vec<(f64, Point)> = rest.iter().map(|at| (first.distance(*at), *at)).collect();
    let mut length = 0.0;
    while let Some(n) = (0..left.len()).min_by(|a, b| left[*a].0.total_cmp(&left[*b].0)) {
        let (far, at) = left.swap_remove(n);
        length += far;
        left.iter_mut()
            .for_each(|(near, other)| *near = near.min(at.distance(*other)));
    }
    length
}
