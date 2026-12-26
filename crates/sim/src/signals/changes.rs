//! Where signals change layer.

use std::collections::HashMap;

use ecad_model::{Board, LayerId, NetId, Nm, Pad, PadKind, Point, Track, TrackShape, Via};

use super::pairs::Signal;
use crate::copper::pad_centre;

/// Halves of a pair that change layer further apart than this, in nanometres, do so each by itself.
const TOGETHER: f64 = 3e6;

/// This far from a via, in nanometres, a track is a line like any other.
const PAST_OPENING: f64 = 1.5e6;

/// One place where a signal goes from one layer to another.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// Places in [`Board::vias`]: one, or one for each half of a pair.
    pub vias: Vec<usize>,
    /// The upper layer, and the lower one.
    pub layers: [LayerId; 2],
}

/// What is joined to each net, so that a via need not look through the whole board.
pub struct Nets<'a> {
    board: &'a Board,
    copper: Vec<LayerId>,
    tracks: HashMap<NetId, Vec<&'a Track>>,
    pads: HashMap<NetId, Vec<(Point, &'a Pad)>>,
    vias: HashMap<NetId, Vec<usize>>,
}

impl<'a> Nets<'a> {
    pub fn new(board: &'a Board) -> Self {
        let mut out = Self {
            board,
            copper: board.copper().collect(),
            tracks: HashMap::new(),
            pads: HashMap::new(),
            vias: HashMap::new(),
        };
        for track in board.tracks.iter() {
            out.tracks.entry(track.net).or_default().push(track);
        }
        for part in board.footprints.iter() {
            for pad in part.pads.iter().filter(|p| p.kind == PadKind::Smd) {
                out.pads.entry(pad.net).or_default().push((pad_centre(part, pad), pad));
            }
        }
        for (i, via) in board.vias.iter().enumerate() {
            out.vias.entry(via.net).or_default().push(i);
        }
        out
    }

    /// Every layer change of a signal. The halves of a pair are taken together where they change
    /// between the same layers beside each other.
    pub fn changes(&self, signal: Signal) -> Vec<Change> {
        let of = |net| {
            let vias = self.vias.get(&net).into_iter().flatten();
            let changes = vias.filter_map(|&via| Some((via, self.layers_joined(via)?)));
            changes.collect::<Vec<_>>()
        };
        let mut partners = signal.partner.map(of).unwrap_or_default();
        let mut out = Vec::new();
        for (via, layers) in of(signal.net) {
            let away = |other: usize| self.board.vias[other].at.distance(self.board.vias[via].at);
            let beside = |&(_, &(other, theirs)): &(usize, &(usize, _))| theirs == layers && away(other) < TOGETHER;
            let nearest = partners.iter().enumerate().filter(beside);
            let nearest = nearest
                .min_by(|a, b| away(a.1.0).total_cmp(&away(b.1.0)))
                .map(|(i, _)| i);
            let mut vias = vec![via];
            vias.extend(nearest.map(|i| partners.remove(i).0));
            out.push(Change { vias, layers });
        }
        out.extend(partners.into_iter().map(|(via, layers)| Change {
            vias: vec![via],
            layers,
        }));
        out
    }

    /// The longest track that leaves a via on a layer, with a place on it past the opening around the
    /// via, and the way it goes there.
    pub fn leaving(&self, via: usize, layer: LayerId) -> Option<(&'a Track, Point, Point)> {
        let via = &self.board.vias[via];
        let tracks = self.tracks.get(&via.net).into_iter().flatten().copied();
        let ours = tracks.filter(|t| t.layer == layer && touches(t, via));
        let longest = ours.max_by(|a, b| length(a).total_cmp(&length(b)))?;
        let (near, far) = match &longest.shape {
            TrackShape::Arc(arc) => return Some((longest, arc.mid, arc.end - arc.start)),
            TrackShape::Line { start, end } if start.distance(via.at) < end.distance(via.at) => (*start, *end),
            TrackShape::Line { start, end } => (*end, *start),
        };
        let along = far - near;
        let share = (PAST_OPENING / length(longest)).min(0.5);
        let step = |d: Nm| (d as f64 * share).round() as Nm;
        Some((longest, near + Point::new(step(along.x), step(along.y)), along))
    }

    /// The highest and the lowest layer that tracks or pads reach a via on, if they are not the same.
    fn layers_joined(&self, number: usize) -> Option<[LayerId; 2]> {
        let via = &self.board.vias[number];
        let tracks = self.tracks.get(&via.net).into_iter().flatten();
        let tracks = tracks.filter(|t| touches(t, via)).map(|t| t.layer);
        let pads = self.pads.get(&via.net).into_iter().flatten().filter(|(at, pad)| {
            let short = pad.size.0.min(pad.size.1) as f64 / 2.0;
            at.distance(via.at) < short
        });
        let pads = pads.flat_map(|(_, pad)| pad.layers.iter());
        let place = |layer: LayerId| self.copper.iter().position(|&c| c == layer);
        let mut places: Vec<usize> = tracks.chain(pads).filter_map(place).collect();
        places.sort_unstable();
        let (first, last) = (*places.first()?, *places.last()?);
        (first < last).then(|| [self.copper[first], self.copper[last]])
    }
}

fn length(track: &Track) -> f64 {
    match &track.shape {
        TrackShape::Line { start, end } => start.distance(*end),
        TrackShape::Arc(arc) => arc.length(),
    }
}

/// Whether a track ends in the pad of a via.
fn touches(track: &Track, via: &Via) -> bool {
    let ends = match &track.shape {
        TrackShape::Line { start, end } => [*start, *end],
        TrackShape::Arc(arc) => [arc.start, arc.end],
    };
    ends.iter().any(|end| end.distance(via.at) < via.size as f64 / 2.0)
}
