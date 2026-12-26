//! Tracks over a gap, slot or split in the plane that brings their current back, or beyond its edge.
//!
//! The return current of a fast edge runs in the plane right under the track, where the loop has the least
//! inductance (Bogatin, *Signal and Power Integrity — Simplified*, 3rd ed., 2018, on the return path; Johnson and
//! Graham, *High-Speed Digital Design*, 1993, on ground planes). Where the plane has a gap the current has to go round
//! it, which adds inductance, noise and radiation. Any gap is found, as neither gives a length that is safe.

use ecad_model::{LayerId, NetId, Nm, Point, Track, TrackShape};
use ecad_rules::{Constraint, Item, ItemId};

use super::super::checks::{Check, Subject, items, never_near};
use super::planes::copper_at;
use super::{Finding, Kind, Scene, is_signal, net_name, shared};

pub(in crate::drc) const GAPS: Check = Check {
    kinds: &[Kind::ReferenceGap],
    subjects: |scene| items(scene, is_checked),
    reach: never_near,
    run: |scene, subject, out| {
        if let Subject::Item(id) = subject
            && let Some(Item::Track(track)) = scene.item(id)
        {
            out.extend(gaps(scene, id, track));
        }
    },
};

/// How far apart the track is looked at. Gaps between areas are at least their clearance, which makers cannot etch
/// below about 0.1 mm.
///
/// shortcut: a gap narrower than this may be missed, look closer if boards with finer clearances turn up.
const STEP: f64 = 25_000.0;

fn is_checked(scene: &Scene, item: Item) -> bool {
    let Item::Track(track) = item else { return false };
    scene.rules.signal_checks().gaps && is_signal(scene, track.net)
}

/// A stretch of a track with no plane under it, from one share of the track's length to another.
struct Stretch {
    from: f64,
    to: f64,
    /// The plane copper just before and after it, if any.
    sides: [Option<NetId>; 2],
}

/// Every stretch of a track with no plane under it, apart from the openings round its own holes.
///
/// shortcut: each piece of track is judged by itself, so a gap where two pieces meet counts as two shorter ones, join
/// them once the net is followed as a whole.
pub(in crate::drc) fn gaps(scene: &Scene, id: ItemId, track: &Track) -> Vec<Finding> {
    let planes = &shared(scene).planes;
    let references = planes.references(track.layer);
    if references.is_empty() {
        return vec![];
    }
    let length = length_of(track);
    let under = |share: f64| plane_under(scene, &references, point_at(track, share), track.net);
    let stretches = stretches(length, &under);
    let holes = holes_at_ends(scene, track);
    let at_hole = |s: &Stretch| {
        holes.iter().any(|&(at, reach)| {
            [s.from, s.to]
                .iter()
                .all(|&share| point_at(track, share).distance(at) <= reach)
        })
    };
    let open = stretches.into_iter().filter(|s| !at_hole(s));
    open.map(|s| finding(scene, id, track, &references, &s, length))
        .collect()
}

/// The stretches where `under` finds nothing, with their ends found to within a micrometre.
fn stretches(length: f64, under: &dyn Fn(f64) -> Option<NetId>) -> Vec<Stretch> {
    let count = (length / STEP).ceil().max(1.0) as usize;
    let shares: Vec<f64> = (0..=count).map(|n| n as f64 / count as f64).collect();
    let found: Vec<Option<NetId>> = shares.iter().map(|&s| under(s)).collect();
    let mut out = Vec::new();
    let mut n = 0;
    while n < found.len() {
        if found[n].is_some() {
            n += 1;
            continue;
        }
        let first = n;
        while n < found.len() && found[n].is_none() {
            n += 1;
        }
        let edge = |covered: usize, open: usize| exact_edge(shares[covered], shares[open], length, under);
        let from = if first == 0 { 0.0 } else { edge(first - 1, first) };
        let to = if n == found.len() { 1.0 } else { edge(n, n - 1) };
        let sides = [
            first.checked_sub(1).and_then(|c| found[c]),
            found.get(n).copied().flatten(),
        ];
        out.push(Stretch { from, to, sides });
    }
    out
}

/// Where between a covered and an open share the plane ends.
fn exact_edge(mut covered: f64, mut open: f64, length: f64, under: &dyn Fn(f64) -> Option<NetId>) -> f64 {
    while (covered - open).abs() * length > 1_000.0 {
        let middle = (covered + open) / 2.0;
        if under(middle).is_some() {
            covered = middle;
        } else {
            open = middle;
        }
    }
    (covered + open) / 2.0
}

fn plane_under(scene: &Scene, references: &[LayerId], at: Point, own: NetId) -> Option<NetId> {
    references.iter().find_map(|&layer| copper_at(scene, layer, at, own))
}

/// Vias and plated holes of the track's net at its ends, with how far the opening round each can reach.
fn holes_at_ends(scene: &Scene, track: &Track) -> Vec<(Point, f64)> {
    let ends = [point_at(track, 0.0), point_at(track, 1.0)];
    let clearance = scene.rules.largest(Constraint::Clearance) as f64;
    let holes = scene.net(track.net).filter_map(|(_, item)| match item {
        Item::Via(via) => Some((via.at, via.size as f64 / 2.0)),
        Item::Pad(footprint, pad) if pad.drill.is_some() => {
            Some((footprint.place.apply(pad.at), pad.size.0.max(pad.size.1) as f64 / 2.0))
        }
        _ => None,
    });
    let at_end = holes.filter(|&(at, radius)| ends.iter().any(|end| end.distance(at) <= radius));
    at_end.map(|(at, radius)| (at, radius + clearance + STEP)).collect()
}

fn finding(
    scene: &Scene,
    id: ItemId,
    track: &Track,
    references: &[LayerId],
    stretch: &Stretch,
    length: f64,
) -> Finding {
    let middle = point_at(track, (stretch.from + stretch.to) / 2.0);
    let layers: Vec<&str> = references
        .iter()
        .map(|&l| scene.board.layers[l.0 as usize].name.as_ref())
        .collect();
    let layers = layers.join(" and ");
    let what = match stretch.sides {
        [Some(a), Some(b)] if a != b => format!(
            "crosses the split between {} and {} on {layers}",
            net_name(scene, a),
            net_name(scene, b)
        ),
        [Some(a), Some(_)] => format!("runs over a gap in {} on {layers}", net_name(scene, a)),
        [Some(a), None] | [None, Some(a)] => format!("runs beyond the edge of {} on {layers}", net_name(scene, a)),
        [None, None] => format!("has no plane copper under it on {layers}"),
    };
    let note = format!(
        "{} {what}. Its return current has to go round, which adds noise and radiates. Move the track over solid \
         copper, or close the gap.",
        net_name(scene, track.net)
    );
    let mut finding = Finding::new(Kind::ReferenceGap, vec![id], middle)
        .on(track.layer)
        .noting(note);
    finding.found = Some(((stretch.to - stretch.from) * length).round() as Nm);
    finding
}

fn length_of(track: &Track) -> f64 {
    match track.shape {
        TrackShape::Line { start, end } => start.distance(end),
        TrackShape::Arc(arc) => arc.length(),
    }
}

/// The place a share of the way along a track.
pub(in crate::drc) fn point_at(track: &Track, share: f64) -> Point {
    let line = |a: Point, b: Point| {
        let along = |p: Nm, q: Nm| p + ((q - p) as f64 * share).round() as Nm;
        Point::new(along(a.x, b.x), along(a.y, b.y))
    };
    match track.shape {
        TrackShape::Line { start, end } => line(start, end),
        TrackShape::Arc(arc) => match arc.sweep() {
            Some(s) => {
                let angle = s.from + s.by * share;
                Point::new(
                    (s.cx + s.radius * angle.cos()).round() as Nm,
                    (s.cy + s.radius * angle.sin()).round() as Nm,
                )
            }
            None => line(arc.start, arc.end),
        },
    }
}
