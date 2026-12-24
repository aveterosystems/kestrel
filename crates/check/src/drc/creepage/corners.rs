//! Where a way along the surface can bend: at the corners of the edge, and all along its round pieces.
//!
//! The shortest way round a slot is like a string pulled tight: straight from corner to corner, touching the round
//! ends and lying on them for a while. So the places where straight ways touch are nodes of a graph, joined by those
//! ways and by walks along the round pieces, and the shortest way is found from node to node.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use ecad_model::{LayerId, Point};
use ecad_rules::ItemId;
use ecad_rules::shape::{Core, Outline, Part};
use rayon::prelude::*;

use super::barriers::Barriers;
use super::legs::{Leg, shortest, touching};
use super::round::Round;

pub(super) struct Corners {
    nodes: Vec<Node>,
    rounds: Vec<Round>,
    /// The nodes on each of the rounds.
    on_rounds: Vec<Vec<usize>>,
}

struct Node {
    at: Point,
    /// The round pieces it is on.
    rounds: Vec<usize>,
    /// The nodes that a straight way leads to.
    ways: Vec<(usize, f64)>,
    /// The end of a piece of the edge, and not only a place where a way touches one.
    outline: Option<Outline>,
}

/// Where a way from the copper of a net first comes to the edge.
pub(super) struct Landing {
    on: On,
    pub leg: Leg,
    pub item: ItemId,
}

#[derive(Clone, Copy)]
enum On {
    Corner(usize),
    Round(usize),
}

/// How far everything is from the copper of a net, by way of the edge.
pub(super) struct Reached<'c> {
    corners: &'c Corners,
    starts: &'c [Landing],
    /// The length of the shortest way to each node, and the landing that it starts with.
    nodes: Vec<Option<(f64, usize)>>,
}

impl Corners {
    /// Finds all ways between corners that are shorter than `limit`.
    pub fn new(barriers: &Barriers, limit: f64) -> Self {
        let mut all = Self {
            nodes: Vec::new(),
            rounds: Vec::new(),
            on_rounds: Vec::new(),
        };
        let mut known = HashMap::new();
        for edge in barriers.edges() {
            match edge {
                Core::Line(a, b) => {
                    all.node(&mut known, *a, None, true);
                    all.node(&mut known, *b, None, true);
                }
                Core::Arc(arc, _) => {
                    let corners = [arc.start, arc.end];
                    for corner in corners.into_iter().filter(|_| arc.start != arc.end) {
                        all.node(&mut known, corner, None, true);
                    }
                    for round in barriers.bare(edge) {
                        // Its ends are nodes, so that a walk can go on to the next piece.
                        for end in round.ends() {
                            let is_near = |corner: &Point| corner.distance(end) < 10.0;
                            let end = corners.into_iter().find(is_near).unwrap_or(end);
                            all.on_rounds.resize(all.rounds.len() + 1, Vec::new());
                            all.node(&mut known, end, Some(all.rounds.len()), false);
                        }
                        all.rounds.push(round);
                    }
                }
                Core::Point(_) | Core::Area(_) => {}
            }
        }
        for [a, b] in all.ways(barriers, limit) {
            let length = a.0.distance(b.0);
            let [a, b] = [a, b].map(|(at, round)| all.node(&mut known, at, round, false));
            if a != b {
                all.nodes[a].ways.push((b, length));
                all.nodes[b].ways.push((a, length));
            }
        }
        all
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.rounds.is_empty()
    }

    /// The node at a place, which is on `round` if there is one.
    fn node(&mut self, known: &mut HashMap<Point, usize>, at: Point, round: Option<usize>, is_corner: bool) -> usize {
        let node = *known.entry(at).or_insert_with(|| {
            self.nodes.push(Node {
                at,
                rounds: Vec::new(),
                ways: Vec::new(),
                outline: is_corner.then(|| Outline::new(vec![Part::new(Core::Point(at), 0.0)])),
            });
            self.nodes.len() - 1
        });
        if let Some(round) = round.filter(|round| !self.nodes[node].rounds.contains(round)) {
            self.nodes[node].rounds.push(round);
            self.on_rounds[round].push(node);
        }
        node
    }

    /// The straight ways between corners and rounds, each as its two ends and the rounds that those are on.
    fn ways(&self, barriers: &Barriers, limit: f64) -> Vec<[(Point, Option<usize>); 2]> {
        let is_way = |a: Point, b: Point| a.distance(b) < limit && barriers.is_on_board(a, b);
        let from_corners = self.nodes.par_iter().enumerate().flat_map_iter(|(n, node)| {
            let corners = self.nodes[n + 1..].iter().map(|other| (other.at, None));
            let rounds = self.rounds.iter().enumerate();
            let touched = rounds.flat_map(|(n, round)| round.touched_from(node.at).map(move |at| (at, Some(n))));
            let ways = corners.chain(touched).filter(move |end| is_way(node.at, end.0));
            ways.map(|end| [(node.at, None), end])
        });
        let from_rounds = self.rounds.par_iter().enumerate().flat_map_iter(|(n, round)| {
            let others = self.rounds.iter().enumerate().skip(n + 1);
            let ways = others.flat_map(move |(other_n, other)| {
                let ends = round.touched_with(other);
                ends.map(move |(own, others)| [(own, Some(n)), (others, Some(other_n))])
            });
            ways.filter(move |[a, b]| is_way(a.0, b.0))
        });
        from_corners.chain(from_rounds).collect()
    }

    /// Where the ways from the copper of a net on a layer come to the edge within `limit`.
    pub fn landings(
        &self,
        barriers: &Barriers,
        layer: LayerId,
        copper: &[(ItemId, &Outline)],
        limit: f64,
    ) -> Vec<Landing> {
        let is_free = |leg: &Leg| barriers.lets_through(leg, layer);
        let mut landings = Vec::new();
        for (n, node) in self.nodes.iter().enumerate() {
            let Some(corner) = &node.outline else { continue };
            let mut best: Option<Landing> = None;
            for &(item, outline) in copper {
                let limit = best.as_ref().map_or(limit, |best| best.leg.length);
                if let Some(leg) = shortest(outline, corner, limit, is_free) {
                    let on = On::Corner(n);
                    best = Some(Landing { on, leg, item });
                }
            }
            landings.extend(best);
        }
        for (n, round) in self.rounds.iter().enumerate() {
            let legs = copper.iter().flat_map(|&(item, outline)| {
                let on = On::Round(n);
                touching(outline, round, limit)
                    .into_iter()
                    .map(move |leg| Landing { on, leg, item })
            });
            let mut legs: Vec<Landing> = legs.collect();
            legs.sort_by(|a, b| a.leg.length.total_cmp(&b.leg.length));
            let first = landings.len();
            for Landing { on, leg, item } in legs {
                let known = |other: &Landing| other.leg.length + round.walk(other.leg.to, leg.to) <= leg.length;
                if !landings[first..].iter().any(known) && is_free(&leg) {
                    landings.push(Landing { on, leg, item });
                }
            }
        }
        landings
    }

    /// Goes on from the landings of a net to every node that is nearer than `limit`.
    pub fn spread<'c>(&'c self, starts: &'c [Landing], limit: f64) -> Reached<'c> {
        let mut reached = Reached {
            corners: self,
            starts,
            nodes: vec![None; self.nodes.len()],
        };
        // Whole nanometres have an order, which numbers with a fraction do not.
        let mut next: BinaryHeap<(Reverse<i64>, usize)> = BinaryHeap::new();
        let mut reach = |nodes: &mut Vec<Option<(f64, usize)>>, node: usize, length: f64, start: usize| {
            if length < nodes[node].map_or(limit, |(best, _)| best) {
                nodes[node] = Some((length, start));
                next.push((Reverse(length as i64), node));
            }
        };
        for (n, Landing { on, leg, .. }) in starts.iter().enumerate() {
            match *on {
                On::Corner(node) => reach(&mut reached.nodes, node, leg.length, n),
                On::Round(round) => {
                    for &node in &self.on_rounds[round] {
                        let length = leg.length + self.rounds[round].walk(leg.to, self.nodes[node].at);
                        reach(&mut reached.nodes, node, length, n);
                    }
                }
            }
        }
        while let Some((Reverse(length), node)) = next.pop() {
            let Some((best, start)) = reached.nodes[node].filter(|(best, _)| *best as i64 == length) else {
                continue;
            };
            for (other, way) in self.ways_from(node) {
                if best + way < reached.nodes[other].map_or(limit, |(best, _)| best) {
                    reached.nodes[other] = Some((best + way, start));
                    next.push((Reverse((best + way) as i64), other));
                }
            }
        }
        reached
    }

    /// The nodes that a straight way or a walk along a round leads to.
    fn ways_from(&self, node: usize) -> impl Iterator<Item = (usize, f64)> {
        let own = &self.nodes[node];
        let walks = own.rounds.iter().flat_map(move |&round| {
            let others = self.on_rounds[round].iter().filter(move |&&other| other != node);
            others.map(move |&other| (other, self.rounds[round].walk(own.at, self.nodes[other].at)))
        });
        own.ways.iter().copied().chain(walks)
    }
}

impl<'c> Reached<'c> {
    /// The whole way to other copper, and the landing it starts with, when it ends with this one.
    pub fn to(&self, end: &Landing) -> Option<(f64, &'c Landing)> {
        let (length, start) = match end.on {
            On::Corner(node) => self.nodes[node]?,
            On::Round(n) => {
                let round = &self.corners.rounds[n];
                let nodes = self.corners.on_rounds[n].iter();
                let from_nodes = nodes.filter_map(|&node| {
                    let (length, start) = self.nodes[node]?;
                    Some((length + round.walk(self.corners.nodes[node].at, end.leg.to), start))
                });
                let starts = self.starts.iter().enumerate();
                let on_it = starts.filter(|(_, start)| matches!(start.on, On::Round(other) if other == n));
                let straight = on_it.map(|(m, start)| (start.leg.length + round.walk(start.leg.to, end.leg.to), m));
                from_nodes.chain(straight).min_by(|a, b| a.0.total_cmp(&b.0))?
            }
        };
        Some((length + end.leg.length, &self.starts[start]))
    }
}
