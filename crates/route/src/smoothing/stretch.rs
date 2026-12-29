//! A stretch of track: what lies between two places that stay, over any number of corners.

use std::collections::{BTreeMap, HashSet};

use ecad_model::{NetId, Point};
use ecad_rules::ItemId;

use super::joints::{Joints, Knot};
use crate::own::OwnCopper;
use crate::route::{clearance, ends, only};
use crate::search::PadEnd;
use crate::shape::{Heading, on_leg};
use crate::tool::Pen;

/// One end of a stretch.
#[derive(Clone, Default)]
pub(super) struct End {
    /// The other end of the one track that goes on from there.
    pub goes_on_to: Option<Point>,
    /// Whether that is an arc, which the stretch has to meet as it did.
    pub is_arc: bool,
    pub pad: Option<PadEnd>,
    /// The two pieces of a straight track that it branches off from.
    pub trunk: Option<[usize; 2]>,
}

pub(super) struct Stretch {
    pub pen: Pen,
    /// The pieces it's made of, in the joints of its net and layer.
    pub pieces: Vec<usize>,
    pub points: Vec<Point>,
    pub ends: [End; 2],
}

impl Stretch {
    /// The tracks it's made of, some of which may go on beyond it.
    pub fn tracks(&self, joints: &Joints) -> HashSet<ItemId> {
        let tracks = self.pieces.iter().flat_map(|&n| &joints.pieces[n].tracks);
        tracks.map(|&track| ItemId::Track(track)).collect()
    }

    /// The ends that one other track goes on from.
    pub fn goes_on_at(&self) -> Vec<Point> {
        let ends = self.ends.iter().zip([self.points.first(), self.points.last()]);
        let goes_on = ends.filter(|(end, _)| end.goes_on_to.is_some());
        goes_on.filter_map(|(_, at)| at.copied()).collect()
    }

    /// The other way round.
    fn turned(mut self) -> Self {
        self.points.reverse();
        self.pieces.reverse();
        self.ends.reverse();
        self
    }
}

/// All stretches that may be laid anew. They start at the same end however the tracks are numbered.
pub(super) fn stretches(joints: &Joints) -> Vec<Stretch> {
    let mut used = vec![false; joints.pieces.len()];
    let mut all = Vec::new();
    for knot in (0..joints.knots.len()).filter(|&knot| !joints.is_passed(knot)) {
        for &first in &joints.knots[knot].pieces {
            if used[first] || !joints.pieces[first].is_movable {
                continue;
            }
            let (mut at, mut piece) = (knot, first);
            let (mut pieces, mut points) = (vec![], vec![joints.knots[knot].at]);
            loop {
                used[piece] = true;
                pieces.push(piece);
                at = joints.other_end(piece, at);
                points.push(joints.knots[at].at);
                if !joints.is_passed(at) {
                    break;
                }
                let next = joints.knots[at].pieces.iter().find(|&&other| other != piece);
                let Some(&next) = next.filter(|&&next| !used[next]) else {
                    break;
                };
                piece = next;
            }
            let stretch = Stretch {
                pen: joints.pieces[first].pen,
                ends: [end(joints, knot, first), end(joints, at, piece)],
                pieces,
                points,
            };
            let is_turned = stretch.points.last() < stretch.points.first();
            all.push(if is_turned { stretch.turned() } else { stretch });
        }
    }
    all.sort_by(|a, b| a.points.cmp(&b.points));
    all
}

/// What is at the end of a stretch, whose last piece is `last`.
fn end(joints: &Joints, knot: usize, last: usize) -> End {
    let at: &Knot = &joints.knots[knot];
    let others: Vec<usize> = at.pieces.iter().copied().filter(|&piece| piece != last).collect();
    let away = |piece: usize| Heading::of(at.at, joints.knots[joints.other_end(piece, knot)].at);
    let trunk = match others[..] {
        [a, b] if !at.is_held && !at.is_on => {
            let is_straight = (away(a).turn(away(b)) - 180.0).abs() < 0.2;
            let are_alike = joints.pieces[a].pen == joints.pieces[b].pen;
            let may_change = joints.pieces[a].is_movable && joints.pieces[b].is_movable;
            (is_straight && are_alike && may_change).then_some([a, b])
        }
        _ => None,
    };
    let goes_on = match others[..] {
        [other] => (!at.is_held || at.is_on && !at.is_covered).then_some(&joints.pieces[other]),
        _ => None,
    };
    End {
        goes_on_to: goes_on.map(|_| joints.knots[joints.other_end(others[0], knot)].at),
        is_arc: goes_on.is_some_and(|piece| piece.is_arc),
        pad: at.pad,
        trunk,
    }
}

/// Whether a stretch goes back and forth, as one does that was made longer on purpose.
pub(super) fn is_meander(points: &[Point]) -> bool {
    const TURNS_BACK: usize = 3;
    let legs: Vec<Heading> = points.windows(2).map(|leg| Heading::of(leg[0], leg[1])).collect();
    // Between two legs that go opposite ways lies a short one, or a slanted one, a bow and another slanted one.
    let is_back = |n: usize| (n + 2..=n + 4).any(|m| legs.get(m).is_some_and(|on| legs[n].turn(*on) > 170.0));
    (0..legs.len()).filter(|&n| is_back(n)).count() >= TURNS_BACK
}

/// The one net whose tracks run beside most of a stretch, on the same layer and not much further off than they must.
pub(super) fn beside(own: OwnCopper, stretch: &Stretch) -> Option<NetId> {
    const STEP: f64 = 500_000.0;
    const MOST: f64 = 0.8;
    let pen = stretch.pen;
    let far = 3 * (pen.width + clearance(own.world, pen, stretch.points[0]));
    let mut along: BTreeMap<NetId, usize> = BTreeMap::new();
    let mut count = 0;
    for leg in stretch.points.windows(2) {
        let way = Heading::of(leg[0], leg[1]);
        let steps = (leg[0].distance(leg[1]) / STEP).ceil().max(1.0) as i64;
        for n in 0..steps {
            let share = |a: i64, b: i64| a + (b - a) * (2 * n + 1) / (2 * steps);
            let at = Point::new(share(leg[0].x, leg[1].x), share(leg[0].y, leg[1].y));
            let mut nets: Vec<NetId> = Vec::new();
            for thing in own.world.near(at, at, far, only(pen.layer)) {
                let thing = own.world.thing(thing);
                let ItemId::Track(other) = thing.id else { continue };
                let (a, b) = ends(own.track(other));
                let turn = if a == b { 90.0 } else { way.turn(Heading::of(a, b)) };
                let is_along = turn.min(180.0 - turn) < 1.0;
                if is_along && thing.net != own.net && on_leg(at, a, b).distance(at) < far as f64 {
                    nets.push(thing.net);
                }
            }
            nets.sort_unstable();
            nets.dedup();
            nets.into_iter().for_each(|net| *along.entry(net).or_default() += 1);
            count += 1;
        }
    }
    let most = along.into_iter().max_by_key(|(_, steps)| *steps)?;
    (most.1 as f64 >= MOST * f64::from(count)).then_some(most.0)
}
