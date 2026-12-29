//! The stretches of a net with no ground right under them, followed over vias, pads and corners until there is ground
//! again.

use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap, HashMap};

use ecad_model::{Nm, Point, Track, TrackShape};
use ecad_rules::shape::{Outline, pad};

use super::nets::OnNet;
use super::returns::{Under, length};
use super::runs::ends_of;
use super::ways::Place;

/// A stretch of a net without ground under it, between two places with ground.
#[derive(Clone)]
pub(super) struct Bare {
    /// Along the middle of the tracks.
    pub track: Vec<Point>,
    /// Where there is ground again, on the same layer.
    pub ends: [Place; 2],
    /// The openings under it: which ground layer, and which one there.
    pub openings: BTreeSet<(usize, u32)>,
    /// How much of it has ground under it after all, where two stretches were taken as one.
    pub covered: Nm,
    /// The stretches of the web it goes over.
    pub over: BTreeSet<usize>,
    /// The nodes of the web at its ends, which no other stretch of the net has both of.
    pub nodes: [usize; 2],
}

/// The tracks of a net in stretches with ground under them and stretches without. Its nodes are the places between
/// those, and the vias, pads and corners where tracks meet.
#[derive(Default)]
pub(super) struct Web {
    nodes: Vec<Node>,
    stretches: Vec<Stretch>,
}

#[derive(Default)]
struct Node {
    /// The ground here, if there is any.
    ground: Option<Place>,
    /// The stretches that lead away.
    on: Vec<usize>,
}

struct Stretch {
    nodes: [usize; 2],
    points: Vec<Point>,
    has_ground: bool,
    openings: BTreeSet<(usize, u32)>,
}

/// How far each node is from where a search started, and by which stretch it was reached.
type Came = HashMap<usize, (Nm, Option<usize>)>;

impl Web {
    pub fn new(under: &Under, on: &OnNet) -> Self {
        let mut web = Self::default();
        let mut corners = Corners::new(on);
        for track in &on.tracks {
            web.follow(under, track, &mut corners);
        }
        web
    }

    fn node(&mut self, ground: Option<Place>) -> usize {
        self.nodes.push(Node { ground, on: vec![] });
        self.nodes.len() - 1
    }

    fn join(&mut self, stretch: Stretch) {
        for node in stretch.nodes {
            self.nodes[node].on.push(self.stretches.len());
        }
        self.stretches.push(stretch);
    }

    /// Adds the stretches of a track.
    fn follow(&mut self, under: &Under, track: &Track, corners: &mut Corners) {
        let Some(layer) = under.copper.layers.iter().position(|on| *on == track.layer) else {
            return;
        };
        let look = under.beneath(layer);
        let places = places_along(track, under.copper.grid.step);
        let found: Vec<Option<Place>> = places.iter().map(|&at| look.ground(at)).collect();
        let [start, end] = ends_of(track).map(|at| self.corner(corners.at(track, at), corners));
        let mut from = start;
        let mut first = 0;
        for some in found.chunk_by(|a, b| a.is_some() == b.is_some()) {
            let (last, has_ground) = (first + some.len() - 1, some[0].is_some());
            // A stretch without ground reaches to the ground on both sides of it.
            let reach = if has_ground { 0 } else { 1 };
            let to = match last + 1 {
                next if next == places.len() && !has_ground => end,
                next if has_ground => self.node(found[next - 1]),
                next => self.node(found[next]),
            };
            if has_ground && first == 0 {
                let node = self.node(found[0]);
                self.join(Stretch::corner([start, node], places[0]));
                from = node;
            }
            self.join(Stretch {
                nodes: [from, to],
                points: places[first.saturating_sub(reach)..(last + reach + 1).min(places.len())].to_vec(),
                has_ground,
                openings: places[first..=last].iter().filter_map(|&at| look.opening(at)).collect(),
            });
            if has_ground && last + 1 == places.len() {
                self.join(Stretch::corner([to, end], places[last]));
            }
            (from, first) = (to, last + 1);
        }
    }

    /// The node of a corner of the net.
    fn corner(&mut self, corner: usize, corners: &mut Corners) -> usize {
        *corners.nodes[corner].get_or_insert_with(|| self.node(None))
    }

    /// The stretches without ground, each from one place with ground to the nearest one before it, so that every
    /// track is gone over about once.
    pub fn bare(&self) -> Vec<Bare> {
        let mut reached = vec![false; self.nodes.len()];
        let mut out = vec![];
        for (node, ground) in self
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(n, node)| Some((n, node.ground?)))
        {
            let is_end = |n: usize| reached[n] && self.nodes[n].ground.is_some_and(|to| to.0 == ground.0);
            let (end, came) = self.search(node, Nm::MAX, |n| !self.stretches[n].has_ground, is_end);
            reached[node] = true;
            let Some((end, to)) = end.and_then(|end| Some((end, self.nodes[end].ground?))) else {
                continue;
            };
            let along = self.along(end, &came);
            if along.track.len() > 1 {
                out.push(Bare {
                    track: along.track,
                    ends: [to, ground],
                    openings: along.openings,
                    covered: along.covered,
                    over: along.over,
                    nodes: [end, node],
                });
            }
        }
        out
    }

    /// Two stretches as one, with what lies between them on the net if that is no longer than `most`.
    pub fn together(&self, a: &Bare, b: &Bare, most: Nm) -> Option<Bare> {
        let between = |from: usize| self.search(a.nodes[from], most, |_| true, |n| b.nodes.contains(&n));
        let found = [0, 1].map(between);
        let far = |(end, came): &(Option<usize>, Came)| end.map_or(Nm::MAX, |end| came[&end].0);
        let near = usize::from(far(&found[1]) < far(&found[0]));
        let (end, came) = &found[near];
        let end = (*end)?;
        let other = usize::from(b.nodes[0] == end);
        // From the far end of the second to its near one, back to the first, and on to the far end of that.
        let mut track = b.track.clone();
        if other == 1 {
            track.reverse();
        }
        let between = self.along(end, came);
        track.extend(between.track);
        match near {
            0 => track.extend(&a.track),
            _ => track.extend(a.track.iter().rev()),
        }
        track.dedup();
        Some(Bare {
            track,
            ends: [b.ends[other], a.ends[1 - near]],
            openings: a
                .openings
                .iter()
                .chain(&b.openings)
                .chain(&between.openings)
                .copied()
                .collect(),
            covered: a.covered + b.covered + between.covered,
            over: a.over.iter().chain(&b.over).chain(&between.over).copied().collect(),
            nodes: [b.nodes[other], a.nodes[1 - near]],
        })
    }

    /// Looks along the net for the nearest node that `is_end`, over the stretches that `may` be used.
    fn search(
        &self,
        from: usize,
        most: Nm,
        may: impl Fn(usize) -> bool,
        is_end: impl Fn(usize) -> bool,
    ) -> (Option<usize>, Came) {
        let mut came: Came = HashMap::from([(from, (0, None))]);
        let mut open = BinaryHeap::from([Reverse((0, from))]);
        while let Some(Reverse((long, node))) = open.pop() {
            if long > came[&node].0 {
                continue;
            }
            if is_end(node) {
                return (Some(node), came);
            }
            for &n in self.nodes[node].on.iter().filter(|&&n| may(n)) {
                let stretch = &self.stretches[n];
                let next = stretch.other(node);
                let long = long + length(&stretch.points);
                if long <= most && came.get(&next).is_none_or(|before| long < before.0) {
                    came.insert(next, (long, Some(n)));
                    open.push(Reverse((long, next)));
                }
            }
        }
        (None, came)
    }

    /// What lies between a node and where a search started.
    fn along(&self, mut node: usize, came: &Came) -> Along {
        let mut along = Along::default();
        while let Some(n) = came[&node].1 {
            let stretch = &self.stretches[n];
            match stretch.nodes[0] == node {
                true => along.track.extend(&stretch.points),
                false => along.track.extend(stretch.points.iter().rev()),
            }
            along.openings.extend(&stretch.openings);
            along.covered += if stretch.has_ground { length(&stretch.points) } else { 0 };
            along.over.insert(n);
            node = stretch.other(node);
        }
        along.track.dedup();
        along
    }
}

/// A line along the net.
#[derive(Default)]
struct Along {
    track: Vec<Point>,
    openings: BTreeSet<(usize, u32)>,
    /// How much of it has ground.
    covered: Nm,
    /// The stretches it goes over.
    over: BTreeSet<usize>,
}

impl Stretch {
    /// From the end of a track to the via, pad or other track that it meets there.
    fn corner(nodes: [usize; 2], at: Point) -> Self {
        Self {
            nodes,
            points: vec![at],
            has_ground: false,
            openings: BTreeSet::new(),
        }
    }

    fn other(&self, node: usize) -> usize {
        self.nodes[usize::from(self.nodes[0] == node)]
    }
}

/// Where tracks of one net meet: in a via, in a pad, or end to end.
struct Corners<'a> {
    on: &'a OnNet<'a>,
    known: HashMap<Meeting, usize>,
    /// The node of each, once it has one.
    nodes: Vec<Option<usize>>,
}

/// shortcut: a track that ends beside the middle of another isn't joined to it, split tracks there first if nets with
/// such branches come out wrong.
#[derive(PartialEq, Eq, Hash)]
enum Meeting {
    Via(usize),
    Pad(usize),
    Ends(Point),
}

impl<'a> Corners<'a> {
    fn new(on: &'a OnNet<'a>) -> Self {
        Self {
            on,
            known: HashMap::new(),
            nodes: vec![],
        }
    }

    fn at(&mut self, track: &Track, at: Point) -> usize {
        let in_via = || {
            let mut vias = self.on.vias.iter();
            vias.position(|via| via.at.distance(at) <= via.widest() as f64 / 2.0)
        };
        let in_pad = || {
            self.on.pads.iter().position(|(_, part, own)| {
                let reach = own.size.0.max(own.size.1) + own.offset.x.abs().max(own.offset.y.abs());
                let is_near = own.layers.contains(track.layer) && part.place.apply(own.at).distance(at) <= reach as f64;
                is_near && Outline::new(pad(&own.on(track.layer), &part.place, 0)).contains(at)
            })
        };
        let meeting = match (in_via(), in_pad()) {
            (Some(via), _) => Meeting::Via(via),
            (None, Some(pad)) => Meeting::Pad(pad),
            (None, None) => Meeting::Ends(at),
        };
        let next = self.nodes.len();
        let corner = *self.known.entry(meeting).or_insert(next);
        if corner == next {
            self.nodes.push(None);
        }
        corner
    }
}

/// Places along a track, no further apart than `step`, with both ends.
fn places_along(track: &Track, step: i64) -> Vec<Point> {
    let line = match track.shape {
        TrackShape::Line { start, end } => vec![start, end],
        TrackShape::Arc(arc) => arc.flatten(step / 10),
    };
    let mut out: Vec<Point> = line.windows(2).flat_map(|w| places_between(w[0], w[1], step)).collect();
    out.extend(line.last());
    out
}

/// Places from one to another, no further apart than `step`, without the last.
pub(super) fn places_between(from: Point, to: Point, step: i64) -> impl Iterator<Item = Point> {
    let count = (from.distance(to) / step as f64).ceil().max(1.0) as i64;
    let along = to - from;
    (0..count).map(move |n| from + Point::new(along.x * n / count, along.y * n / count))
}
