//! Whether the checks tell of all copper that is too near other copper or a hole, and of nothing else.

use std::collections::{HashMap, HashSet};

use ecad_check::drc::{Checked, Kind};
use ecad_model::*;
use ecad_rules::{Constraint, Item, ItemId, Reason, Rules};

use super::shape::COARSE;
use super::{Piece, pairs_within, pieces};

/// What the checks allow below the limit, in nanometres.
const TOLERANCE: f64 = 500.0;

/// How far the judge may be off: a curve on both sides, and corners on whole nanometres.
const DOUBT: f64 = 2.0 * COARSE + 5.0;

type Pair = (ItemId, ItemId);

fn pair(a: ItemId, b: ItemId) -> Pair {
    (a.min(b), a.max(b))
}

/// What the checks say of two pieces of copper.
fn told(checked: &Checked) -> HashMap<Pair, HashSet<Kind>> {
    const KINDS: [Kind; 4] = [Kind::Clearance, Kind::Short, Kind::TracksCrossing, Kind::HoleClearance];
    let mut told: HashMap<Pair, HashSet<Kind>> = HashMap::new();
    for finding in checked.findings().iter().filter(|f| KINDS.contains(&f.kind)) {
        if let [a, b] = finding.items[..] {
            told.entry(pair(a, b)).or_default().insert(finding.kind);
        }
    }
    told
}

#[derive(Default)]
pub struct Verdict {
    /// Pairs near enough to be measured, on each layer.
    pub compared: usize,
    pub too_near: usize,
    /// Pairs within a hair of the limit, on which the judge has no say.
    pub in_doubt: usize,
    pub wrong: Vec<String>,
}

/// What the judge finds of a pair: whether it is sure, and the figures.
type Near = HashMap<Pair, (bool, String)>;

/// Compares every two pieces of copper, and every hole with all copper.
pub fn judge(board: &Board, checked: &Checked) -> Verdict {
    let (rules, pieces, told) = (checked.rules(), pieces(board), told(checked));
    let pieces: Vec<&Piece> = pieces.iter().collect();
    let largest = [Constraint::Clearance, Constraint::HoleClearance].map(|constraint| rules.largest(constraint));
    let reach = largest[0].max(largest[1]) as f64 + 1000.0;
    let mut verdict = Verdict::default();
    let (mut near, mut in_holes) = (Near::new(), Near::new());
    for (n, m) in pairs_within(&pieces, reach) {
        let (a, b) = (pieces[n], pieces[m]);
        if a.net == b.net && a.net != NetId::NONE {
            continue;
        }
        let may_meet = may_meet(board, [a, b]);
        let is_tied = is_tied(board, a, b) || is_tied(board, b, a);
        let mut note = |near: &mut Near, gap: f64, limit: f64, layer: LayerId| {
            verdict.compared += 1;
            let words = format!("{:?} and {:?} on {layer:?}: {gap:.0} of {limit:.0} nm", a.id, b.id);
            if gap < limit - DOUBT && !may_meet && !is_tied {
                near.insert(pair(a.id, b.id), (true, words));
            } else if gap < limit + DOUBT {
                verdict.in_doubt += usize::from(!may_meet);
                near.entry(pair(a.id, b.id)).or_insert((false, words));
            }
        };
        for layer in LayerSet(a.all_layers().0 & b.all_layers().0).iter() {
            if let Some(gap) = a.gap(b, layer, reach)
                && let Some(limit) = copper_limit(rules, board, [a, b], layer)
            {
                note(&mut near, gap, limit, layer);
            }
        }
        for (drilled, copper) in [(a, b), (b, a)] {
            for layer in LayerSet(drilled.drilled.0 & copper.layers.0).iter() {
                if let Some(gap) = drilled.hole_gap(copper, layer, reach)
                    && let Some(limit) = hole_limit(rules, board, [drilled, copper], layer)
                {
                    note(&mut in_holes, gap, limit, layer);
                }
            }
        }
    }
    let is_copper = |kind: &Kind| *kind != Kind::HoleClearance;
    for (near, is_wanted) in [
        (&near, &is_copper as &dyn Fn(&Kind) -> bool),
        (&in_holes, &|_: &Kind| true),
    ] {
        for (pair, (_, words)) in near.iter().filter(|(_, (is_sure, _))| *is_sure) {
            verdict.too_near += 1;
            if !told.get(pair).is_some_and(|kinds| kinds.iter().any(is_wanted)) {
                verdict.wrong.push(format!("missed: {words}"));
            }
        }
    }
    let known: HashSet<ItemId> = pieces.iter().map(|piece| piece.id).collect();
    for (pair, kinds) in told
        .iter()
        .filter(|(pair, _)| known.contains(&pair.0) && known.contains(&pair.1))
    {
        let copper = kinds.iter().any(is_copper) && !near.contains_key(pair);
        let hole = kinds.contains(&Kind::HoleClearance) && !in_holes.contains_key(pair);
        if copper || hole {
            verdict.wrong.push(format!("not so: {pair:?} {kinds:?}"));
        }
    }
    verdict.wrong.sort();
    verdict
}

/// Pairs that nothing has to be said about, by the rules of KiCad.
fn may_meet(board: &Board, [a, b]: [&Piece; 2]) -> bool {
    let (Some(first), Some(second)) = (a.id.find(board), b.id.find(board)) else {
        return true;
    };
    let is_one_pad = match (first, second) {
        (Item::Pad(f, p), Item::Pad(g, q)) => std::ptr::eq(f, g) && !p.number.is_empty() && p.number == q.number,
        _ => false,
    };
    (a.net == b.net && a.net == NetId::NONE) || is_one_pad || is_free(board, first) || is_free(board, second)
}

/// Whether `pad` is one of a net tie that leads to the net of `other`. How near that may come depends on where it meets
/// the tie, on which the judge has no say.
fn is_tied(board: &Board, pad: &Piece, other: &Piece) -> bool {
    let Some(Item::Pad(part, pad)) = pad.id.find(board) else {
        return false;
    };
    let mut groups = part.net_ties.iter().filter(|group| group.contains(&pad.number));
    groups.any(|group| {
        let mut pads = part.pads.iter().filter(|p| group.contains(&p.number));
        pads.any(|p| p.net == other.net)
    })
}

/// Whether it is the pad of a pin that may be joined to anything, and is not joined yet.
pub fn is_free(board: &Board, item: Item) -> bool {
    let Item::Pad(_, pad) = item else { return false };
    let name = &board.nets[pad.net.0 as usize].name;
    &*pad.pin_type == "free" && name.contains("unconnected-(")
}

/// Below which gap two pieces are too near. `None` where they may touch.
fn copper_limit(rules: &Rules, board: &Board, pieces: [&Piece; 2], layer: LayerId) -> Option<f64> {
    let [a, b] = pieces.map(|piece| piece.id.find(board));
    let asked = rules.ask(Constraint::Clearance, a?, b, Some(layer));
    let may_touch = asked.reason == Reason::NetTie || asked.min.is_none_or(|min| min < 0);
    let are_fills = matches!((a?, b?), (Item::Zone(..), Item::Zone(..)));
    let slack = if are_fills { 0.5 } else { TOLERANCE };
    (!may_touch).then(|| (asked.least() as f64 - slack).max(1.0))
}

/// The same between a hole and copper. Copper may not be in a hole even where no distance is asked for.
fn hole_limit(rules: &Rules, board: &Board, [drilled, copper]: [&Piece; 2], layer: LayerId) -> Option<f64> {
    let asked = rules.ask(
        Constraint::HoleClearance,
        drilled.id.find(board)?,
        copper.id.find(board),
        Some(layer),
    );
    (asked.reason != Reason::NetTie).then(|| (asked.least() as f64 - TOLERANCE).max(1.0))
}
