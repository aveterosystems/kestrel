//! Where the tracks of one net on one layer join each other and everything else, and which of these places have to stay
//! so that nothing comes apart.

use std::collections::{BTreeMap, HashMap};

use ecad_model::{LayerId, Point, TrackShape};
use ecad_rules::shape::{self, Core, Outline, Part};
use ecad_rules::{Item, ItemId};

use crate::own::OwnCopper;
use crate::route::{ends, only, straight_out};
use crate::search::PadEnd;
use crate::shape::on_leg;
use crate::tool::Pen;

/// Ends this near to the middle of a track are on it, as rounding puts them.
const ON_LINE: f64 = 5.0;

/// A track, or the part of one between two places where something joins it.
pub(super) struct Piece {
    /// It's several where they lie on each other.
    pub tracks: Vec<u32>,
    /// The knots at its ends.
    pub ends: [usize; 2],
    pub pen: Pen,
    pub is_movable: bool,
    pub is_arc: bool,
}

/// A place where pieces end.
#[derive(Default)]
pub(super) struct Knot {
    pub at: Point,
    pub pieces: Vec<usize>,
    /// Whether something other than tracks needs it where it is.
    pub is_held: bool,
    /// Whether it touches a pad, a via or a copper shape, which what ends there must not leave.
    pub is_on: bool,
    /// Whether its middle is on a pad or via, where nobody sees a corner.
    pub is_covered: bool,
    /// The long pad that it's in.
    pub pad: Option<PadEnd>,
}

#[derive(Default)]
pub(super) struct Joints {
    pub pieces: Vec<Piece>,
    pub knots: Vec<Knot>,
    /// The pieces of each track, from its start on.
    pub of_track: BTreeMap<u32, Vec<usize>>,
}

/// A pad, via or other copper that a track touches.
struct Touched {
    middle: Option<Point>,
    pad: Option<PadEnd>,
    thing: u32,
    tracks: Vec<u32>,
}

impl Joints {
    /// The joints of some tracks, which are all that the net has on a layer.
    pub fn new(own: OwnCopper, layer: LayerId, tracks: &[u32], is_movable: impl Fn(u32) -> bool) -> Self {
        let mut cuts: BTreeMap<u32, Vec<Point>> = BTreeMap::new();
        let mut touched: BTreeMap<u32, Touched> = BTreeMap::new();
        let mut brushing: Vec<(u32, u32)> = Vec::new();
        for &n in tracks {
            let (a, b) = ends(own.track(n));
            cuts.entry(n).or_default().extend([a, b]);
            for thing in touching(own, layer, n) {
                match own.world.thing(thing).id {
                    ItemId::Track(m) if m > n => match meetings(own, n, m) {
                        found if found.is_empty() => brushing.push((n, m)),
                        found => {
                            for (track, at) in found {
                                cuts.entry(track).or_default().push(at);
                            }
                        }
                    },
                    ItemId::Track(_) => {}
                    _ => touched
                        .entry(thing)
                        .or_insert_with(|| look(own, layer, thing))
                        .tracks
                        .push(n),
                }
            }
        }
        for one in touched.values() {
            for &n in &one.tracks {
                let track = own.track(n);
                let (a, b) = ends(track);
                let places = cuts.entry(n).or_default();
                let is_line = matches!(track.shape, TrackShape::Line { .. });
                if is_line && !places.iter().any(|&at| is_at(own, one.thing, at, track.width)) {
                    let nearest = one.middle.map_or(a, |middle| on_leg(middle, a, b));
                    places.push(nearest);
                }
            }
        }
        let mut joints = Self::default();
        joints.cut(own, cuts, is_movable);
        joints.hold(own, layer, touched.into_values().collect(), &brushing);
        joints
    }

    /// Cuts the tracks into pieces at these places.
    fn cut(&mut self, own: OwnCopper, cuts: BTreeMap<u32, Vec<Point>>, is_movable: impl Fn(u32) -> bool) {
        let mut known: HashMap<Point, usize> = HashMap::new();
        for (n, mut places) in cuts {
            let track = own.track(n);
            let (a, b) = ends(track);
            let is_line = matches!(track.shape, TrackShape::Line { .. });
            if !is_line {
                places = vec![a, b];
            }
            places.sort_by(|p, q| p.distance(a).total_cmp(&q.distance(a)));
            places.dedup();
            for pair in places.windows(2) {
                let ends = [pair[0], pair[1]].map(|at| {
                    *known.entry(at).or_insert_with(|| {
                        self.knots.push(Knot { at, ..Knot::default() });
                        self.knots.len() - 1
                    })
                });
                let pen = Pen {
                    net: track.net,
                    width: track.width,
                    layer: track.layer,
                };
                let is_movable = is_line && is_movable(n);
                let beside = &self.knots[ends[0]].pieces;
                let twin = beside.iter().copied().find(|&other| {
                    let other = &self.pieces[other];
                    let is_same = other.ends == ends || other.ends == [ends[1], ends[0]];
                    is_same && other.pen == pen && !other.is_arc && is_line
                });
                if let Some(twin) = twin {
                    self.pieces[twin].tracks.push(n);
                    self.pieces[twin].is_movable &= is_movable;
                    self.of_track.entry(n).or_default().push(twin);
                    continue;
                }
                ends.iter()
                    .for_each(|&knot| self.knots[knot].pieces.push(self.pieces.len()));
                self.of_track.entry(n).or_default().push(self.pieces.len());
                self.pieces.push(Piece {
                    tracks: vec![n],
                    ends,
                    pen,
                    is_movable,
                    is_arc: !is_line,
                });
            }
        }
    }

    /// Finds what has to stay for the sake of pads, vias and areas.
    fn hold(&mut self, own: OwnCopper, layer: LayerId, touched: Vec<Touched>, brushing: &[(u32, u32)]) {
        let mut whole = Groups::of(self.knots.len());
        self.pieces.iter().for_each(|piece| whole.join(piece.ends));
        for one in touched {
            let pieces = one.tracks.iter().filter_map(|n| self.of_track.get(n)).flatten();
            let pieces: Vec<&Piece> = pieces.map(|&n| &self.pieces[n]).collect();
            let ends = pieces
                .iter()
                .flat_map(|piece| piece.ends.map(|end| (end, piece.pen.width)));
            let on = ends.filter(|&(end, width)| is_at(own, one.thing, self.knots[end].at, width));
            let mut on: Vec<usize> = on.map(|(end, _)| end).collect();
            on.sort_unstable();
            on.dedup();
            for &knot in &on {
                self.knots[knot].is_on = true;
                self.knots[knot].is_covered |= one.middle.is_some() && is_at(own, one.thing, self.knots[knot].at, 0);
            }
            // Of places on it that tracks join to each other there, one is enough.
            let mut local = Groups::of(on.len());
            for piece in pieces {
                if let [Ok(a), Ok(b)] = piece.ends.map(|end| on.binary_search(&end)) {
                    local.join([a, b]);
                }
            }
            let mut kept: BTreeMap<usize, usize> = BTreeMap::new();
            for (n, &knot) in on.iter().enumerate() {
                let far = |knot: usize| one.middle.map_or(0.0, |middle| middle.distance(self.knots[knot].at));
                let best = kept.entry(local.first(n)).or_insert(knot);
                if far(knot) < far(*best) {
                    *best = knot;
                }
            }
            for knot in kept.into_values() {
                self.knots[knot].is_held = true;
                self.knots[knot].pad = self.knots[knot].pad.or(one.pad);
            }
            on.windows(2).for_each(|pair| whole.join([pair[0], pair[1]]));
        }
        self.hold_in_areas(own, layer);
        // Tracks that touch side by side and are joined by nothing else.
        for &(n, m) in brushing {
            let knot_of = |track| Some(self.pieces[*self.of_track.get(track)?.first()?].ends[0]);
            if let (Some(a), Some(b)) = (knot_of(&n), knot_of(&m))
                && whole.first(a) != whole.first(b)
            {
                let both = self
                    .pieces
                    .iter_mut()
                    .filter(|piece| piece.tracks.contains(&n) || piece.tracks.contains(&m));
                both.for_each(|piece| piece.is_movable = false);
            }
        }
    }

    /// What lies in a filled area of the net is joined to it anywhere.
    fn hold_in_areas(&mut self, own: OwnCopper, layer: LayerId) {
        const STEP: f64 = 250_000.0;
        let (world, zones) = (own.world, &own.world.board().zones);
        let is_poured = zones
            .iter()
            .any(|zone| zone.net == own.net && !zone.teardrop && zone.layers.contains(layer));
        if !is_poured {
            return;
        }
        let is_in = |at: Point| {
            let mut hits = world.pours_at(at);
            hits.any(|hit| hit.net == own.net && hit.layer == layer && !zones[hit.zone as usize].teardrop)
        };
        for knot in self.knots.iter_mut().filter(|knot| is_in(knot.at)) {
            knot.is_held = true;
        }
        for piece in &mut self.pieces {
            let [a, b] = piece.ends.map(|end| &self.knots[end]);
            let steps = (a.at.distance(b.at) / STEP) as i64;
            let passes = (1..=steps).any(|n| {
                let share = |a: i64, b: i64| a + (b - a) * n / (steps + 1);
                is_in(Point::new(share(a.at.x, b.at.x), share(a.at.y, b.at.y)))
            });
            piece.is_movable &= a.is_held || b.is_held || !passes;
        }
    }

    /// Whether a stretch may go on through a knot: two pieces that are alike meet there, and nothing else does.
    pub fn is_passed(&self, knot: usize) -> bool {
        let knot = &self.knots[knot];
        let [a, b] = knot.pieces[..] else { return false };
        let (a, b) = (&self.pieces[a], &self.pieces[b]);
        !knot.is_held && a.is_movable && b.is_movable && a.pen == b.pen
    }

    pub fn other_end(&self, piece: usize, knot: usize) -> usize {
        let [a, b] = self.pieces[piece].ends;
        if a == knot { b } else { a }
    }
}

/// The copper of the net that touches a track.
fn touching(own: OwnCopper, layer: LayerId, n: u32) -> Vec<u32> {
    let track = own.track(n);
    let copper = shape::track(track);
    let (min, max) = (copper.bounds.min, copper.bounds.max);
    let near = own.world.near(min, max, 1, only(layer));
    let touches = |&thing: &u32| {
        let other = own.world.thing(thing);
        let is_own = other.is_copper_of(own.net) && other.rings.contains(layer) && other.id != ItemId::Track(n);
        is_own && other.bounds.intersects(&copper.bounds) && other.body(own.world.board()).copper.touches(&copper)
    };
    near.filter(touches).collect()
}

/// The places where the middles of two tracks meet, each on the track that is cut there.
fn meetings(own: OwnCopper, n: u32, m: u32) -> Vec<(u32, Point)> {
    let (one, other) = (own.track(n), own.track(m));
    let (a, b) = (ends(one), ends(other));
    let is_line = |shape: &TrackShape| matches!(shape, TrackShape::Line { .. });
    let mut found = Vec::new();
    for (track, line, ends) in [(n, a, b), (m, b, a)] {
        for end in [ends.0, ends.1] {
            let is_on = match is_line(&own.track(track).shape) {
                true => on_leg(end, line.0, line.1).distance(end) <= ON_LINE,
                false => end == line.0 || end == line.1,
            };
            if is_on {
                found.push((track, end));
            }
        }
    }
    if found.is_empty()
        && is_line(&one.shape)
        && is_line(&other.shape)
        && let Some(at) = shape::crossing(a, b)
    {
        found.extend([(n, at), (m, at)]);
    }
    found
}

fn look(own: OwnCopper, layer: LayerId, thing: u32) -> Touched {
    let (middle, pad) = match own.world.item(thing) {
        Some(Item::Pad(part, pad)) => {
            let look = pad.on(layer);
            (Some(shape::pad_centre(&look, &part.place)), Some(straight_out(&look)))
        }
        Some(Item::Via(via)) => (Some(via.at), None),
        _ => (None, None),
    };
    Touched {
        middle,
        pad,
        thing,
        tracks: Vec::new(),
    }
}

/// Whether the end of a track of some width at a place touches a thing.
fn is_at(own: OwnCopper, thing: u32, at: Point, width: i64) -> bool {
    let end = Outline::new(vec![Part::new(Core::Point(at), width as f64 / 2.0)]);
    own.world.thing(thing).body(own.world.board()).copper.touches(&end)
}

/// Which of so many things hang together.
struct Groups(Vec<usize>);

impl Groups {
    fn of(count: usize) -> Self {
        Self((0..count).collect())
    }

    fn first(&self, mut n: usize) -> usize {
        while self.0[n] != n {
            n = self.0[n];
        }
        n
    }

    fn join(&mut self, [a, b]: [usize; 2]) {
        let (a, b) = (self.first(a), self.first(b));
        self.0[a.max(b)] = a.min(b);
    }
}
