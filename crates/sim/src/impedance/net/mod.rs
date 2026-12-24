//! Impedance along the tracks of a net on a real board.
//!
//! Every quarter of a millimetre the board is cut across the track. What copper the cut meets, on
//! the track's own layer and on those above and below, makes a cross-section to solve.
//!
//! - `copper`: the board's copper, and what a cut meets of it
//! - `cut`: from what a cut meets to a cross-section

mod copper;
mod cut;

use std::collections::{HashMap, HashSet};

use ecad_model::{Board, LayerId, NetId, Nm, PadKind, Point, Track, TrackShape};
use rayon::prelude::*;

use super::answer::on_grid;
use super::section::Section;
use super::shape::shape;
use super::stackup::Stackup;
use super::trust::about_stackup;
use crate::Problem;
use copper::BoardCopper;
use cut::{Cut, Meeting};

/// How far apart the cuts are. What is shorter than this along the track can be missed.
const STEP: f64 = 250_000.0;
/// Planes are open around a hole by its pad and about this much.
const AROUND_HOLE: f64 = 250_000.0;

/// How the current of a track finds its way back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Return {
    /// Copper above or below covers the whole width of the track.
    Whole,
    /// Copper above or below covers a part of the width.
    Partial,
    /// Only copper beside the track, on its own layer.
    Beside,
    /// None close enough to matter.
    Missing,
    /// The planes are open, but only for one of the net's own holes.
    AtHole,
    /// The track runs inside a copper area of its own net, which is no line at all.
    Inside,
}

/// A stretch of track whose cross-section stays the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    /// A place in [`Board::tracks`].
    pub track: usize,
    pub layer: LayerId,
    pub from: Point,
    pub to: Point,
    pub width: Nm,
    /// Ohms of the track by itself, within about 0.15 % of a finer grid. `None` where no
    /// copper brings the current back.
    pub impedance: Option<f64>,
    /// Ohms between the track and its partner, where that runs beside it.
    pub differential: Option<f64>,
    pub path: Return,
    /// The nearest layers above and below that cover the whole width of the track.
    pub planes: [Option<LayerId>; 2],
}

/// The tracks of a net, piece by piece.
#[derive(Clone, Debug)]
pub struct AlongNet {
    pub pieces: Vec<Piece>,
    /// What makes the figures doubtful, such as areas that were never filled.
    pub doubts: Vec<Problem>,
    /// What was taken for granted, in words for the user.
    pub assumptions: Vec<String>,
}

/// Where one cut goes, and what it stands for.
struct Sample {
    track: usize,
    from: Point,
    to: Point,
    meeting: Meeting,
}

/// Works out every track of a net. `partner` is the other net of a differential pair.
pub fn along_net(board: &Board, stack: &Stackup, net: NetId, partner: Option<NetId>) -> AlongNet {
    let copper = BoardCopper::new(board);
    let tracks: Vec<(usize, &Track)> = board.tracks.iter().enumerate().filter(|(_, t)| t.net == net).collect();
    let samples: Vec<Sample> = tracks
        .par_iter()
        .flat_map_iter(|&(i, track)| samples(i, track, partner, stack, &copper))
        .collect();
    let sections: HashSet<&Section> = samples.iter().filter_map(|s| s.meeting.section.as_ref()).collect();
    let solved: HashMap<&Section, [Option<f64>; 2]> =
        sections.into_par_iter().map(|s| (s, impedances(stack, s))).collect();
    let holes = holes(board, net);
    let mut pieces: Vec<Piece> = Vec::new();
    for sample in &samples {
        let piece = piece(board, sample, &solved, &holes);
        match pieces.last_mut() {
            Some(last) if carries_on(board, last, &piece) => last.to = piece.to,
            _ => pieces.push(piece),
        }
    }
    AlongNet {
        pieces,
        doubts: crate::stack::unfilled(board, None),
        assumptions: assumptions(stack),
    }
}

fn assumptions(stack: &Stackup) -> Vec<String> {
    let mut out: Vec<String> = [
        "Each cut is solved as if the line went on like that for ever. Bends, vias, pads and the ends of openings are \
         not lines, and the figures close to them are only a hint.",
        "Filled areas of every other net, and the tracks of those nets, carry the return current. Whether they are \
         joined to each other is not looked at.",
        "The nearest track on each side counts, if it runs within 30 degrees of the same way. Tracks on other layers \
         are not looked at.",
        "Solder mask covers all tracks on the outer layers.",
    ]
    .map(String::from)
    .to_vec();
    out.extend(about_stackup(stack));
    out
}

/// Cuts along one track, evenly spaced.
fn samples(i: usize, track: &Track, partner: Option<NetId>, stack: &Stackup, copper: &BoardCopper) -> Vec<Sample> {
    let points = match &track.shape {
        TrackShape::Line { start, end } => vec![*start, *end],
        TrackShape::Arc(arc) => arc.flatten(5000),
    };
    let mut out = Vec::new();
    for ends in points.windows(2).filter(|w| w[0] != w[1]) {
        let (from, along) = (ends[0], ends[1] - ends[0]);
        let count = (ends[0].distance(ends[1]) / STEP).ceil().max(1.0);
        let at = |s: f64| {
            let part = |d: Nm| (d as f64 * s / count).round() as Nm;
            from + Point::new(part(along.x), part(along.y))
        };
        out.extend((0..count as usize).map(|k| {
            let cut = Cut::new(track, at(k as f64 + 0.5), along);
            Sample {
                track: i,
                from: at(k as f64),
                to: at(k as f64 + 1.0),
                meeting: cut.meeting(stack, copper, partner),
            }
        }));
    }
    out
}

/// Of the first track by itself, and against the second.
fn impedances(stack: &Stackup, section: &Section) -> [Option<f64>; 2] {
    let Ok((_, matrices)) = shape(stack, section).and_then(|s| on_grid(&s, 1.0)) else {
        return [None; 2];
    };
    let count = section.tracks.len();
    let against: Vec<f64> = (0..count).map(|i| [1.0, -1.0].get(i).copied().unwrap_or(0.0)).collect();
    let pair = (count > 1).then(|| matrices.impedance.between(&against, &against));
    [Some(matrices.impedance.at(0, 0)), pair]
}

/// The net's own holes, with how far the planes around them may be open.
fn holes(board: &Board, net: NetId) -> Vec<(Point, f64)> {
    let vias = board.vias.iter().filter(|v| v.net == net).map(|v| (v.at, v.size));
    let pads = board.footprints.iter().flat_map(|f| {
        let ours = f.pads.iter().filter(|p| p.net == net && p.kind == PadKind::Through);
        ours.map(|p| (f.place.apply(p.at), p.size.0.max(p.size.1)))
    });
    vias.chain(pads)
        .map(|(at, size)| (at, size as f64 / 2.0 + AROUND_HOLE))
        .collect()
}

fn piece(
    board: &Board,
    sample: &Sample,
    solved: &HashMap<&Section, [Option<f64>; 2]>,
    holes: &[(Point, f64)],
) -> Piece {
    let track = &board.tracks[sample.track];
    let meeting = &sample.meeting;
    let [impedance, pair] = meeting
        .section
        .as_ref()
        .and_then(|s| solved.get(s).copied())
        .unwrap_or_default();
    let middle = Point::new((sample.from.x + sample.to.x) / 2, (sample.from.y + sample.to.y) / 2);
    let open = !matches!(meeting.path, Return::Whole | Return::Inside);
    let at_hole = open && holes.iter().any(|(at, reach)| at.distance(middle) < *reach);
    Piece {
        track: sample.track,
        layer: track.layer,
        from: sample.from,
        to: sample.to,
        width: track.width,
        impedance,
        differential: pair.filter(|_| meeting.has_partner),
        path: if at_hole { Return::AtHole } else { meeting.path },
        planes: meeting.planes,
    }
}

/// Whether a piece only makes the one before longer, along the same straight track.
fn carries_on(board: &Board, last: &Piece, next: &Piece) -> bool {
    let straight = matches!(board.tracks[last.track].shape, TrackShape::Line { .. });
    let moved = Piece {
        from: last.from,
        to: last.to,
        ..*next
    };
    straight && last.to == next.from && moved == *last
}
