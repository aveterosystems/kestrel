//! Where the copper of a net touches, and which of those places join it.
//!
//! Copper that touches is one conductor. But tracks drawn in short steps touch their next neighbour and the one after
//! that as well, and joining all of those would cut the corner and make the way shorter than it is. So the closest come
//! first, and a place is left out if the way round to it is about as short as the copper is wide.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use ecad_model::{LayerId, Point, Rect};

use super::islands::Island;
use super::strands::Strand;
use crate::sets::Sets;

/// Closer than this, in nanometres, two ends are the same place.
const SAME: f64 = 1000.0;

/// A place on the copper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Spot {
    /// So far down a strand.
    Strand(usize, f64),
    /// On one layer of an island.
    Island(usize, LayerId),
}

/// Copper between two spots.
#[derive(Clone, Copy, Debug)]
pub(super) enum Way {
    /// Down a strand, from one place on it to another.
    Strand(usize, f64, f64),
    /// Through the barrel of an island, from the upper layer to the lower one, and where that is.
    Barrel(Point, [LayerId; 2]),
}

/// Two spots whose copper touches.
struct Touch {
    spots: [usize; 2],
    gap: f64,
    /// The two are only joined if the way round is longer than this.
    round: f64,
}

/// Spots, what lies between them, and which of them are one place. The pin of every pad has a spot, joined or not.
pub(super) struct Web {
    pub spots: Vec<Spot>,
    pub ways: Vec<(Way, [usize; 2])>,
    same: Sets,
}

impl Web {
    /// The number that stands for the place of a spot.
    pub fn place(&mut self, spot: usize) -> usize {
        self.same.find(spot as u32) as usize
    }

    pub fn new(strands: &[Strand], islands: &[Island]) -> Self {
        let mut found = Found::default();
        for (i, strand) in strands.iter().enumerate() {
            found.spot(Spot::Strand(i, 0.0));
            found.spot(Spot::Strand(i, strand.length()));
        }
        for (i, island) in islands.iter().enumerate() {
            if let Some(layer) = island.pin {
                found.spot(Spot::Island(i, layer));
            }
        }
        found.between_strands(strands);
        found.strands_on_islands(strands, islands);
        found.between_islands(islands);
        let Found { spots, mut touches } = found;
        let mut ways = ways(&spots, islands);
        let mut same = Sets::new(spots.len());
        // Spots at one place have nothing between them.
        ways.retain(|(way, [a, b])| {
            let is_one = match way {
                Way::Strand(_, from, to) => to - from < 1.0,
                Way::Barrel(_, [upper, lower]) => upper == lower,
            };
            if is_one {
                same.join(*a as u32, *b as u32);
            }
            !is_one
        });
        let mut near: HashMap<usize, Vec<(usize, f64)>> = HashMap::new();
        for (way, ends) in &ways {
            let length = if let Way::Strand(_, from, to) = way {
                to - from
            } else {
                0.0
            };
            let [a, b] = ends.map(|end| same.find(end as u32) as usize);
            near.entry(a).or_default().push((b, length));
            near.entry(b).or_default().push((a, length));
        }
        touches.sort_by(|a, b| a.gap.total_cmp(&b.gap));
        for Touch { spots, round, .. } in touches {
            let [a, b] = spots.map(|spot| same.find(spot as u32) as usize);
            if a != b && !is_within(&near, &mut same, [a, b], round) {
                same.join(a as u32, b as u32);
                let (kept, gone) = (a.min(b), a.max(b));
                let theirs = near.remove(&gone).unwrap_or_default();
                near.entry(kept).or_default().extend(theirs);
            }
        }
        Self { spots, ways, same }
    }
}

#[derive(Default)]
struct Found {
    spots: Vec<Spot>,
    touches: Vec<Touch>,
}

impl Found {
    fn spot(&mut self, spot: Spot) -> usize {
        self.spots.push(spot);
        self.spots.len() - 1
    }

    fn touch(&mut self, spots: [Spot; 2], gap: f64, round: f64) {
        let spots = spots.map(|spot| self.spot(spot));
        self.touches.push(Touch { spots, gap, round });
    }

    fn between_strands(&mut self, strands: &[Strand]) {
        let bounds: Vec<Rect> = strands.iter().map(bounds).collect();
        for (i, a) in strands.iter().enumerate() {
            for (j, b) in strands.iter().enumerate().skip(i + 1) {
                if a.layer != b.layer || !bounds[i].intersects(&bounds[j]) {
                    continue;
                }
                let wide = a.half + b.half;
                let mut ends = |(i, a): (usize, &Strand), (j, b): (usize, &Strand)| {
                    for end in [0.0, a.length()] {
                        let (along, gap) = b.nearest(a.at(end));
                        if gap <= wide {
                            let round = if gap <= SAME { 0.0 } else { 2.0 * (gap + wide) };
                            self.touch([Spot::Strand(i, end), Spot::Strand(j, along)], gap, round);
                        }
                    }
                };
                ends((i, a), (j, b));
                ends((j, b), (i, a));
                for [on_a, on_b] in a.crossings(b) {
                    self.touch([Spot::Strand(i, on_a), Spot::Strand(j, on_b)], 0.0, 2.0 * wide);
                }
            }
        }
    }

    fn strands_on_islands(&mut self, strands: &[Strand], islands: &[Island]) {
        for (k, island) in islands.iter().enumerate() {
            let around = island.bounds();
            for (i, strand) in strands.iter().enumerate() {
                if !island.is_on(strand.layer) || !bounds(strand).intersects(&around) {
                    continue;
                }
                let (nearest, _) = strand.nearest(island.middle);
                for along in [nearest, 0.0, strand.length()] {
                    let at = strand.at(along);
                    if island.from(strand.layer, at) <= strand.half {
                        let gap = at.distance(island.middle);
                        let spots = [Spot::Strand(i, along), Spot::Island(k, strand.layer)];
                        self.touch(spots, gap, 2.0 * (gap + strand.half));
                    }
                }
            }
        }
    }

    fn between_islands(&mut self, islands: &[Island]) {
        let bounds: Vec<Rect> = islands.iter().map(Island::bounds).collect();
        for (i, a) in islands.iter().enumerate() {
            for (j, b) in islands.iter().enumerate().skip(i + 1) {
                if !bounds[i].intersects(&bounds[j]) {
                    continue;
                }
                if let Some(layer) = a.touches(b) {
                    let gap = a.middle.distance(b.middle);
                    self.touch([Spot::Island(i, layer), Spot::Island(j, layer)], gap, 2.0 * gap);
                }
            }
        }
    }
}

fn bounds(strand: &Strand) -> Rect {
    let points = strand.pieces.iter().flat_map(|p| [p.from, p.to]);
    Rect::around(points).grown(strand.half.ceil() as i64)
}

/// The copper from each spot to the next, down every strand and through every barrel.
fn ways(spots: &[Spot], islands: &[Island]) -> Vec<(Way, [usize; 2])> {
    let mut strands: HashMap<usize, Vec<(f64, usize)>> = HashMap::new();
    let mut barrels: HashMap<usize, Vec<(LayerId, usize)>> = HashMap::new();
    for (i, spot) in spots.iter().enumerate() {
        match *spot {
            Spot::Strand(strand, along) => strands.entry(strand).or_default().push((along, i)),
            Spot::Island(island, layer) => barrels.entry(island).or_default().push((layer, i)),
        }
    }
    let mut out = vec![];
    for (strand, mut on) in strands {
        on.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.extend(
            on.windows(2)
                .map(|w| (Way::Strand(strand, w[0].0, w[1].0), [w[0].1, w[1].1])),
        );
    }
    for (island, mut on) in barrels {
        // The board lists its layers from the top, whatever their numbers are.
        let place = |layer: LayerId| islands[island].copper.iter().position(|c| c.0 == layer);
        on.sort_by_key(|(layer, _)| place(*layer));
        out.extend(
            on.windows(2)
                .map(|w| (Way::Barrel(islands[island].middle, [w[0].0, w[1].0]), [w[0].1, w[1].1])),
        );
    }
    // In an order that is the same each time.
    out.sort_by_key(|(_, ends)| *ends);
    out
}

/// Whether one place can be reached from another within so many nanometres.
fn is_within(near: &HashMap<usize, Vec<(usize, f64)>>, same: &mut Sets, [from, to]: [usize; 2], reach: f64) -> bool {
    let mut best: HashMap<usize, f64> = HashMap::from([(from, 0.0)]);
    let mut next = BinaryHeap::from([(Reverse(0_u64), from)]);
    while let Some((_, at)) = next.pop() {
        if at == to {
            return true;
        }
        let so_far = best[&at];
        for &(other, length) in near.get(&at).into_iter().flatten() {
            let (other, length) = (same.find(other as u32) as usize, so_far + length);
            if length <= reach && best.get(&other).is_none_or(|known| length < *known) {
                best.insert(other, length);
                next.push((Reverse(length as u64), other));
            }
        }
    }
    false
}
