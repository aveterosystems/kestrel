//! Nets that keep further apart than the courtyards see to, such as those of a high voltage.

use std::collections::{HashMap, HashSet};

use ecad_model::*;
use ecad_rules::{Constraint, Item, Rules};

use super::taken::MARGIN;
use super::{Body, Spot, moved, separation};

/// What is kept between any two pads as it is, half of it round each.
const USUAL: Nm = 2 * MARGIN;

/// Pairs of nets, both ways round, with how far their pads have to be from each other.
#[derive(Default)]
pub(crate) struct Strict {
    pairs: HashMap<(NetId, NetId), Nm>,
    pub most: Nm,
}

impl Strict {
    // shortcut: goes by one pad of each net on the first copper layer, look at each pad when a rule by place or layer
    // asks for more
    pub fn of(rules: &Rules) -> Self {
        let mut strict = Self::default();
        let Some(layer) = rules.board().copper().next() else {
            return strict;
        };
        if rules.largest(Constraint::Clearance) <= USUAL {
            return strict;
        }
        let mut known = HashSet::from([NetId::NONE]);
        let footprints = rules.board().footprints.iter();
        let pads = footprints.flat_map(|f| f.pads.iter().map(move |pad| (pad.net, Item::Pad(f, pad))));
        let nets: Vec<(NetId, Item)> = pads.filter(|(net, _)| known.insert(*net)).collect();
        for (n, &(one, item)) in nets.iter().enumerate() {
            for &(other, near) in &nets[n + 1..] {
                let least = rules.ask(Constraint::Clearance, item, Some(near), Some(layer)).least();
                if least > USUAL {
                    strict.most = strict.most.max(least);
                    strict.pairs.extend([((one, other), least), ((other, one), least)]);
                }
            }
        }
        strict
    }

    /// How much further from each other the pads of two bodies on a side would have to be. 0 where they are fine.
    pub fn short(&self, (a, spot_a): (&Body, Spot), (b, spot_b): (&Body, Spot), side: usize) -> Nm {
        if self.most == 0 {
            return 0;
        }
        let whole = |body: &Body, spot: Spot| {
            let whole = body.poses[spot.turn as usize].whole[side];
            (!whole.is_empty()).then(|| moved(&whole, spot.at))
        };
        let is_near = |one: &Rect, other: &Rect| separation(one, other) < self.most;
        let Some((all_a, all_b)) = whole(a, spot_a).zip(whole(b, spot_b)) else {
            return 0;
        };
        if !is_near(&all_a, &all_b) {
            return 0;
        }
        // Only what is close to the other body can be too close to one of its pads.
        let others: Vec<(NetId, Rect)> = pads(b, spot_b, side).filter(|pad| is_near(&pad.1, &all_a)).collect();
        let mut most = 0;
        for (net, own) in pads(a, spot_a, side).filter(|pad| is_near(&pad.1, &all_b)) {
            for (near, other) in &others {
                let apart = separation(&own, other).max(0);
                // Most pads are far enough apart for any pair of nets, and that is quicker to tell than which these are.
                if self.most - apart > most {
                    let least = self.pairs.get(&(net, *near)).copied().unwrap_or(0);
                    most = most.max(least - apart);
                }
            }
        }
        most
    }
}

fn pads(body: &Body, spot: Spot, side: usize) -> impl Iterator<Item = (NetId, Rect)> {
    let places = body.poses[spot.turn as usize].pads[side].iter();
    let nets = body.pad_nets[side].iter().copied();
    nets.zip(places.map(move |r| moved(r, spot.at)))
}
