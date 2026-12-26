//! How narrow tracks hang together, and how far each place on them is from the edge of a pad along them.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashSet};

use ecad_model::{LayerId, Point, Rect};
use ecad_rules::ItemId;
use ecad_rules::shape::Outline;

/// A straight piece of a narrow track.
pub(super) struct Piece {
    pub track: ItemId,
    pub layer: LayerId,
    pub ends: [Point; 2],
    /// Half its width.
    pub half: f64,
}

/// The place that is farthest from a pad on the narrow tracks that are nearest to it.
pub(super) struct Farthest {
    pub pad: ItemId,
    pub track: ItemId,
    pub layer: LayerId,
    pub at: Point,
    pub distance: f64,
}

/// A place on a piece where something joins it, by how far it is from the start.
type Stop = (f64, usize);

/// Pieces, with nodes where they meet. Whatever joins at one place shares a node, or is a step of no length away.
pub(super) struct Ways {
    pieces: Vec<Piece>,
    stops: Vec<Vec<Stop>>,
    /// Pads by the pieces that run in them, which costs no length.
    inside: Vec<Vec<(f64, f64)>>,
    steps: Vec<Vec<(usize, f64)>>,
    /// The nodes at the edge of a pad.
    starts: Vec<(usize, ItemId)>,
}

/// How often the place where a piece leaves a pad is halved, which is a nanometre on any board.
const HALVINGS: usize = 40;

impl Ways {
    pub fn new(pieces: Vec<Piece>) -> Self {
        let mut ways = Self {
            stops: vec![Vec::new(); pieces.len()],
            inside: vec![Vec::new(); pieces.len()],
            pieces,
            steps: Vec::new(),
            starts: Vec::new(),
        };
        let ends: Vec<[usize; 2]> = (0..ways.pieces.len())
            .map(|n| [0.0, ways.pieces[n].length()].map(|along| ways.stop(n, along)))
            .collect();
        // shortcut: every end is held against every piece, sort the pieces by place once a net has tens of thousands
        for (n, nodes) in ends.iter().enumerate() {
            for (at, &node) in ways.pieces[n].ends.into_iter().zip(nodes) {
                for other in 0..ways.pieces.len() {
                    let is_near = other != n && ways.pieces[other].layer == ways.pieces[n].layer;
                    if let Some(along) = ways.pieces[other].meets(at).filter(|_| is_near) {
                        let there = ways.stop(other, along);
                        ways.link(node, there, 0.0);
                    }
                }
            }
        }
        ways
    }

    /// A new node on a piece.
    fn stop(&mut self, piece: usize, along: f64) -> usize {
        let node = self.steps.len();
        self.steps.push(Vec::new());
        self.stops[piece].push((along, node));
        node
    }

    fn link(&mut self, a: usize, b: usize, length: f64) {
        self.steps[a].push((b, length));
        self.steps[b].push((a, length));
    }

    /// Takes in a pad or via of the net, by its outline on a layer. The way goes on through a via, and starts at the
    /// edge of a pad.
    pub fn meet<'o>(&mut self, id: ItemId, is_pad: bool, outline: impl Fn(LayerId) -> Option<&'o Outline>) {
        let mut before: Option<usize> = None;
        for n in 0..self.pieces.len() {
            let covered = outline(self.pieces[n].layer).and_then(|outline| self.pieces[n].part_on(outline));
            let Some((from, to)) = covered else { continue };
            self.inside[n].push((from, to));
            for along in [from, to] {
                let node = self.stop(n, along);
                match is_pad {
                    true => self.starts.push((node, id)),
                    false => before.into_iter().for_each(|before| self.link(before, node, 0.0)),
                }
                before = Some(node);
            }
        }
    }

    /// The farthest place for each pad that narrow tracks lead from, and the tracks that lead to none.
    pub fn measure(mut self) -> (Vec<Farthest>, HashSet<ItemId>) {
        let mut legs = Vec::new();
        for n in 0..self.pieces.len() {
            let mut stops = std::mem::take(&mut self.stops[n]);
            stops.sort_by(|a, b| a.0.total_cmp(&b.0));
            for pair in stops.windows(2) {
                let [(from, a), (to, b)] = [pair[0], pair[1]];
                let middle = (from + to) / 2.0;
                let is_inside = self.inside[n]
                    .iter()
                    .any(|(start, end)| (*start..=*end).contains(&middle));
                let length = if is_inside { 0.0 } else { to - from };
                self.link(a, b, length);
                legs.push((n, pair[0], pair[1], length));
            }
        }
        let known = self.distances();
        let (mut farthest, mut astray) = (BTreeMap::<ItemId, Farthest>::new(), HashSet::new());
        for (n, (from, a), (_, b), length) in legs {
            let piece = &self.pieces[n];
            let (Some((near, pad)), Some((far, _))) = (known[a], known[b]) else {
                astray.insert(piece.track);
                continue;
            };
            let distance = (near + far + length) / 2.0;
            if farthest.get(&pad).is_none_or(|known| known.distance < distance) {
                let found = Farthest {
                    pad,
                    track: piece.track,
                    layer: piece.layer,
                    at: piece.at(from + distance - near),
                    distance,
                };
                farthest.insert(pad, found);
            }
        }
        (farthest.into_values().collect(), astray)
    }

    /// How far each node is from a pad, and from which.
    fn distances(&self) -> Vec<Option<(f64, ItemId)>> {
        let mut known = vec![None; self.steps.len()];
        let start = |&(node, pad): &(usize, ItemId)| Reverse((0, node, pad));
        let mut open: BinaryHeap<Reverse<(i64, usize, ItemId)>> = self.starts.iter().map(start).collect();
        while let Some(Reverse((distance, node, pad))) = open.pop() {
            if known[node].is_some() {
                continue;
            }
            known[node] = Some((distance as f64, pad));
            for &(next, length) in &self.steps[node] {
                if known[next].is_none() {
                    open.push(Reverse((distance + length.round() as i64, next, pad)));
                }
            }
        }
        known
    }
}

impl Piece {
    fn length(&self) -> f64 {
        self.ends[0].distance(self.ends[1])
    }

    fn at(&self, along: f64) -> Point {
        let [a, b] = self.ends;
        let share = along / self.length().max(1.0);
        let part = |from: i64, to: i64| from + ((to - from) as f64 * share).round() as i64;
        Point::new(part(a.x, b.x), part(a.y, b.y))
    }

    /// How far along the place nearest to `p` is.
    fn nearest(&self, p: Point) -> f64 {
        let ([a, b], length) = (self.ends, self.length().max(1.0));
        let [along, to] = [b - a, p - a].map(|d| (d.x as f64, d.y as f64));
        ((along.0 * to.0 + along.1 * to.1) / length).clamp(0.0, self.length())
    }

    /// Where an end at `p` joins it, if it does.
    fn meets(&self, p: Point) -> Option<f64> {
        let along = self.nearest(p);
        (self.at(along).distance(p) <= self.half).then_some(along)
    }

    /// The part of its middle line that is on a pad or via, or so near that the copper of both touches.
    fn part_on(&self, outline: &Outline) -> Option<(f64, f64)> {
        let half = self.half as i64;
        if !outline.bounds.grown(half).intersects(&Rect::around(self.ends)) {
            return None;
        }
        self.part_in(outline).or_else(|| self.part_in(&outline.grown(half)))
    }

    /// The part of its middle line that is in an outline without bays.
    fn part_in(&self, outline: &Outline) -> Option<(f64, f64)> {
        let bounds = outline.bounds;
        let middle = Point::new((bounds.min.x + bounds.max.x) / 2, (bounds.min.y + bounds.max.y) / 2);
        let has = |along: f64| outline.contains(self.at(along));
        let inner = [self.nearest(middle), 0.0, self.length()]
            .into_iter()
            .find(|along| has(*along))?;
        let edge = |mut outside: f64| {
            let mut inside = inner;
            if has(outside) {
                return outside;
            }
            for _ in 0..HALVINGS {
                let middle = (inside + outside) / 2.0;
                *(if has(middle) { &mut inside } else { &mut outside }) = middle;
            }
            inside
        };
        Some((edge(0.0), edge(self.length())))
    }
}
