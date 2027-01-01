//! Chips, relays and other parts of three pads or more whose sides don't face what they go to: turned on the spot, with
//! the small parts that stand at their pins, their nets would get much shorter.

use std::collections::{BTreeMap, BTreeSet};

use ecad_model::{Board, MM, NetId, Nm, Point};
use ecad_rules::shape::pad_centre;

use super::{
    Fault, Unfinished,
    trees::{joins, tree},
};

/// What a turn has to save at least. No part on the finished boards by P. Salmony (Phil's Lab) would save 4 mm, and two
/// relays that faced away from their terminals saved 17 and 18 mm.
const LEAST: f64 = (6 * MM) as f64;
/// A part that is no further than this from a pin it is joined to goes with the chip.
const AT_PIN: f64 = (4 * MM) as f64;

pub(super) fn find(board: &Board, is_placed: &impl Fn(usize) -> bool) -> Vec<Unfinished> {
    let pads = Pads::new(board, is_placed);
    let mut found: Vec<_> = pads
        .of
        .iter()
        .filter(|(part, its)| its.len() > 2 && !board.footprints[**part].locked)
        .filter_map(|(part, its)| {
            let middle = middle(its);
            let (quarters, saves) = pads.best_turn(&pads.with_helpers(*part, board), middle)?;
            let what = Fault::Facing {
                part: *part,
                quarters,
                saves,
            };
            Some(Unfinished { what, at: middle })
        })
        .collect();
    found.sort_by_key(|one| match one.what {
        Fault::Facing { part, saves, .. } => (-saves, part),
        _ => (0, 0),
    });
    found
}

/// Where pads are that take tracks.
struct Pads {
    of: BTreeMap<usize, Vec<(NetId, Point)>>,
    on: BTreeMap<NetId, Vec<(usize, Point)>>,
}

impl Pads {
    fn new(board: &Board, is_placed: &impl Fn(usize) -> bool) -> Self {
        let (mut of, mut on) = (BTreeMap::<_, Vec<_>>::new(), BTreeMap::<_, Vec<_>>::new());
        for (n, part) in board.footprints.iter().enumerate().filter(|(n, _)| is_placed(*n)) {
            for pad in part.pads.iter().filter(|pad| joins(board, pad.net)) {
                let at = pad_centre(pad, &part.place);
                of.entry(n).or_default().push((pad.net, at));
                on.entry(pad.net).or_default().push((n, at));
            }
        }
        Self { of, on }
    }

    /// The part, and the smaller ones that stand at its pins, or at those that do.
    fn with_helpers(&self, part: usize, board: &Board) -> BTreeSet<usize> {
        let size = self.of[&part].len();
        let mut group = BTreeSet::from([part]);
        loop {
            let more: Vec<usize> = self
                .of
                .iter()
                .filter(|(n, its)| its.len() < size && !group.contains(n) && !board.footprints[**n].locked)
                .filter(|(n, its)| self.nearest(**n, its).is_some_and(|near| group.contains(&near)))
                .map(|(n, _)| *n)
                .collect();
            if more.is_empty() {
                return group;
            }
            group.extend(more);
        }
    }

    /// The part whose pad is nearest to one of these on the same net, if it is near.
    fn nearest(&self, part: usize, its: &[(NetId, Point)]) -> Option<usize> {
        let others = its.iter().flat_map(|(net, at)| {
            let all = self.on[net].iter().filter(|(other, _)| *other != part);
            all.map(|(other, there)| (at.distance(*there), *other))
        });
        let near = others.min_by(|a, b| a.0.total_cmp(&b.0))?;
        (near.0 < AT_PIN).then_some(near.1)
    }

    /// The turn that saves most, in quarters anticlockwise, and how much. None if the parts stand well.
    fn best_turn(&self, group: &BTreeSet<usize>, middle: Point) -> Option<(u8, Nm)> {
        let nets: BTreeSet<NetId> = group.iter().flat_map(|n| &self.of[n]).map(|(net, _)| *net).collect();
        // What only joins the turned parts to each other stays as it is.
        let leaving = nets
            .iter()
            .map(|net| &self.on[net])
            .filter(|pads| pads.iter().any(|(n, _)| !group.contains(n)));
        let leaving: Vec<_> = leaving.collect();
        let length = |quarters: u8| -> f64 {
            let of_net = |pads: &&Vec<(usize, Point)>| {
                let place = |(n, at): &(usize, Point)| match group.contains(n) {
                    true => turned(*at, middle, quarters),
                    false => *at,
                };
                tree(&pads.iter().map(place).collect::<Vec<_>>())
            };
            leaving.iter().map(of_net).sum()
        };
        let (quarters, then) = (1..4).map(|n| (n, length(n))).min_by(|a, b| a.1.total_cmp(&b.1))?;
        let saves = length(0) - then;
        (saves > LEAST).then_some((quarters, saves as Nm))
    }
}

fn middle(pads: &[(NetId, Point)]) -> Point {
    let side = |of: fn(&Point) -> Nm| {
        let all = pads.iter().map(|(_, at)| of(at));
        let ends = all.fold((Nm::MAX, Nm::MIN), |(low, high), at| (low.min(at), high.max(at)));
        i64::midpoint(ends.0, ends.1)
    };
    Point::new(side(|at| at.x), side(|at| at.y))
}

/// Anticlockwise as it is seen, with y going down.
fn turned(at: Point, middle: Point, quarters: u8) -> Point {
    let (x, y) = (at.x - middle.x, at.y - middle.y);
    let (x, y) = match quarters {
        1 => (y, -x),
        2 => (-x, -y),
        3 => (-y, x),
        _ => (x, y),
    };
    Point::new(middle.x + x, middle.y + y)
}
