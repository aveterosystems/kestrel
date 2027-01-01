//! The cuts along a track, and joining what they give to pieces of the same impedance.

use std::collections::HashMap;

use ecad_model::{Board, NetId, Nm, PadKind, Point, Rect, Track, TrackShape};

use super::copper::BoardCopper;
use super::cut::{Care, Cut, Meeting};
use super::{Piece, Return};
use crate::impedance::section::Section;
use crate::impedance::stackup::Stackup;

/// How far apart the cuts are. What is shorter than this along the track can be missed.
const STEP: f64 = 250_000.0;
/// Cuts for each of those steps at the line's own pads and vias, where the copper changes within a step.
/// `tests/openings.rs` has what it takes to come out as in three dimensions.
const CLOSER: usize = 5;
/// Planes are open around a hole by its pad and about this much.
const AROUND_HOLE: f64 = 250_000.0;

/// What a cut comes to.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Solved {
    /// Ohms of the track by itself, and against its partner.
    pub ohms: [Option<f64>; 2],
    /// Seconds per metre of the track by itself.
    pub delay: Option<f64>,
    /// Ohms per metre of the track by itself, at each of [`RESISTANCE_HERTZ`](super::RESISTANCE_HERTZ).
    pub resistance: Option<[f64; 4]>,
}

/// Where one cut goes, and what it stands for.
#[derive(Clone)]
pub(super) struct Sample {
    track: usize,
    from: Point,
    to: Point,
    pub meeting: Meeting,
}

/// Cuts along one track, evenly spaced.
pub(super) fn samples(
    i: usize,
    track: &Track,
    partner: Option<NetId>,
    stack: &Stackup,
    copper: &BoardCopper,
    care: &Care,
) -> Vec<Sample> {
    let points = match &track.shape {
        TrackShape::Line { start, end } => vec![*start, *end],
        TrackShape::Arc(arc) => arc.flatten(5000),
    };
    let mut out = Vec::new();
    for ends in points.windows(2).filter(|w| w[0] != w[1]) {
        let (from, along) = (ends[0], ends[1] - ends[0]);
        let steps = (ends[0].distance(ends[1]) / STEP).ceil().max(1.0) as usize;
        let at = |s: f64| {
            let part = |d: Nm| (d as f64 * s / steps as f64).round() as Nm;
            from + Point::new(part(along.x), part(along.y))
        };
        for step in 0..steps {
            let (from, to) = (step as f64, step as f64 + 1.0);
            let near = Rect::around([at(from), at(to)]).grown(AROUND_HOLE as Nm);
            let count = if copper.has_end(&near, track.layer, track.net) {
                CLOSER
            } else {
                1
            };
            let part = |k: f64| at(from + k / count as f64);
            out.extend((0..count).map(|k| {
                let cut = Cut::new(care, track, part(k as f64 + 0.5), along);
                Sample {
                    track: i,
                    from: part(k as f64),
                    to: part(k as f64 + 1.0),
                    meeting: cut.meeting(stack, copper, partner),
                }
            }));
        }
    }
    out
}

pub(super) fn join(board: &Board, net: NetId, samples: &[Sample], solved: &HashMap<Section, Solved>) -> Vec<Piece> {
    let holes = holes(board, net);
    let mut out: Vec<Piece> = Vec::new();
    for sample in samples {
        let found = sample.meeting.section.as_ref().and_then(|s| solved.get(s).copied());
        let piece = piece(board, sample, found.unwrap_or_default(), &holes);
        match out.last_mut() {
            Some(last) if carries_on(board, last, &piece) => last.to = piece.to,
            _ => out.push(piece),
        }
    }
    out
}

/// The net's own holes, with how far the planes around them may be open.
fn holes(board: &Board, net: NetId) -> Vec<(Point, f64)> {
    let vias = board.vias.iter().filter(|v| v.net == net).map(|v| (v.at, v.widest()));
    let pads = board.footprints.iter().flat_map(|f| {
        let ours = f.pads.iter().filter(|p| p.net == net && p.kind == PadKind::Through);
        ours.map(|p| {
            let sizes = p.others.iter().map(|look| look.size).chain([p.size]);
            let widest = sizes.map(|(width, height)| width.max(height)).max();
            (f.place.apply(p.at), widest.unwrap_or(0))
        })
    });
    vias.chain(pads)
        .map(|(at, size)| (at, size as f64 / 2.0 + AROUND_HOLE))
        .collect()
}

fn piece(board: &Board, sample: &Sample, solved: Solved, holes: &[(Point, f64)]) -> Piece {
    let [impedance, pair] = solved.ohms;
    let track = &board.tracks[sample.track];
    let meeting = &sample.meeting;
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
        delay: solved.delay,
        resistance: solved.resistance,
        differential: pair.filter(|_| meeting.has_partner),
        apart: false,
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
