//! Where the two halves of a differential pair run beside each other.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_diff_pair_coupling.cpp`.
//! Copyright (C) CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::{Arc3, LayerId, NetId, Nm, Point, Sweep, Track, TrackShape};
use ecad_rules::shape::{Core, Outline, Part, Side};
use ecad_rules::{Item, ItemId};

use super::Scene;

/// A track with its place on the board.
pub(in crate::drc) type Placed<'a> = (ItemId, &'a Track);

/// A stretch of two tracks beside each other, with nothing in between.
pub(in crate::drc) struct Stretch<'a> {
    pub tracks: [Placed<'a>; 2],
    pub layer: LayerId,
    pub length: f64,
    /// The middle of the stretch on the first track.
    pub middle: Point,
    /// From edge to edge.
    pub gap: f64,
}

/// Every stretch of one track beside others.
pub(in crate::drc) fn beside<'a>(scene: &Scene, track: Placed<'a>, others: &[Placed<'a>]) -> Vec<Stretch<'a>> {
    let on_layer = others.iter().filter(|(_, other)| other.layer == track.1.layer);
    let stretches = on_layer.filter_map(|&other| {
        let (length, way, ends) = match (track.1.shape, other.1.shape) {
            (TrackShape::Line { start: a, end: b }, TrackShape::Line { start: c, end: d }) => {
                lines((a, b), (c, d), false)?
            }
            (TrackShape::Arc(a), TrackShape::Arc(b)) => arcs(&a, &b, track.1.width)?,
            _ => return None,
        };
        let is_free = !is_blocked(scene, [track, other], way.across, &ends);
        let middle = match ends[..] {
            [start, end, ..] => Point::new((start.x + end.x) / 2, (start.y + end.y) / 2),
            _ => way.across.0,
        };
        is_free.then(|| Stretch {
            tracks: [track, other],
            layer: track.1.layer,
            length,
            middle,
            gap: way.distance - (track.1.width + other.1.width) as f64 / 2.0,
        })
    });
    stretches.collect()
}

/// Every stretch of one track along others on other layers, whatever lies between: what lies there is the field
/// solver's to weigh. The gap is across the board, from edge to edge, and less than nought where the two overlap.
///
/// shortcut: arcs over arcs are left out, add them once a board routes curved buses on two layers.
pub(in crate::drc) fn alongside<'a>(track: Placed<'a>, others: &[Placed<'a>]) -> Vec<Stretch<'a>> {
    let off_layer = others.iter().filter(|(_, other)| other.layer != track.1.layer);
    let stretches = off_layer.filter_map(|&other| {
        let (length, way, ends) = match (track.1.shape, other.1.shape) {
            (TrackShape::Line { start: a, end: b }, TrackShape::Line { start: c, end: d }) => {
                lines((a, b), (c, d), true)?
            }
            _ => return None,
        };
        let middle = match ends[..] {
            [start, end, ..] => Point::new((start.x + end.x) / 2, (start.y + end.y) / 2),
            _ => way.across.0,
        };
        Some(Stretch {
            tracks: [track, other],
            layer: track.1.layer,
            length,
            middle,
            gap: way.distance - (track.1.width + other.1.width) as f64 / 2.0,
        })
    });
    stretches.collect()
}

/// The shortest way from one middle line to the other, and a line across to look for obstacles.
struct Way {
    distance: f64,
    across: Side,
}

/// How long two things run beside each other, the way across, and where the stretch ends on both.
/// Of arcs the ends are not needed.
type Beside = (f64, Way, Vec<Point>);

/// With `above` the two are on different layers, and may lie right over each other.
fn lines(a: Side, b: Side, above: bool) -> Option<Beside> {
    let (d, e) = (a.1 - a.0, b.1 - b.0);
    if a.0.distance(a.1) < 2.0 || b.0.distance(b.1) < 2.0 || !are_parallel(a, b, above) {
        return None;
    }
    let (dx, dy) = (d.x as f64, d.y as f64);
    let whole = dx * dx + dy * dy;
    let along = |p: Point| ((p.x - a.0.x) as f64 * dx + (p.y - a.0.y) as f64 * dy) / whole;
    let (c, d) = (along(b.0), along(b.1));
    let (from, to) = (c.min(d).max(0.0), c.max(d).min(1.0));
    if from >= to {
        return None;
    }
    let place = |t: f64| Point::new(a.0.x + (dx * t).round() as Nm, a.0.y + (dy * t).round() as Nm);
    let onto = |p: Point| {
        let (ex, ey) = (e.x as f64, e.y as f64);
        let t = ((p.x - b.0.x) as f64 * ex + (p.y - b.0.y) as f64 * ey) / (ex * ex + ey * ey);
        Point::new(b.0.x + (ex * t).round() as Nm, b.0.y + (ey * t).round() as Nm)
    };
    let (start, end) = (place(from), place(to));
    let (start_on_b, end_on_b) = (onto(start), onto(end));
    let way = Way {
        distance: start.distance(start_on_b).min(end.distance(end_on_b)),
        across: (start, start_on_b),
    };
    Some((
        start_on_b.distance(end_on_b),
        way,
        vec![start, end, start_on_b, end_on_b],
    ))
}

/// How far away the lines of two parallel tracks may cross: where the coordinates of KiCad end.
const FAR: f64 = i32::MAX as f64;

/// Whether two lines are parallel, or so nearly that rounding may be why they are not.
fn are_parallel(a: Side, b: Side, above: bool) -> bool {
    let (d, e, offset) = (a.1 - a.0, b.1 - b.0, b.0 - a.0);
    let cross = |u: Point, v: Point| u.x as f64 * v.y as f64 - u.y as f64 * v.x as f64;
    let turn = cross(d, e);
    if turn == 0.0 {
        return above || cross(d, offset) != 0.0;
    }
    let along = cross(offset, e) / turn;
    let (x, y) = (a.0.x as f64 + d.x as f64 * along, a.0.y as f64 + d.y as f64 * along);
    x.abs() > FAR || y.abs() > FAR
}

/// Arcs run beside each other when they turn round the same place.
fn arcs(a: &Arc3, b: &Arc3, width: Nm) -> Option<Beside> {
    let (s, t) = (a.sweep()?, b.sweep()?);
    let apart = (s.cx - t.cx).hypot(s.cy - t.cy);
    let larger = s.radius.max(t.radius);
    if apart >= width as f64 || (s.radius - t.radius).abs() / larger > 0.5 || apart > larger * 0.5 {
        return None;
    }
    // Both from the lower angle up, and seen from where the first one starts.
    let low = |s: &Sweep| if s.by < 0.0 { s.from + s.by } else { s.from };
    let turn = std::f64::consts::TAU;
    let offset = (low(&t) - low(&s)).rem_euclid(turn);
    let ways = [offset, offset - turn].map(|from| (from.max(0.0), (from + t.by.abs()).min(s.by.abs())));
    let (from, to) = ways.into_iter().max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))?;
    if to - from <= SMALLEST_TURN {
        return None;
    }
    let start = low(&s);
    let [on_a, on_b] = [&s, &t].map(|sweep| stretch(sweep, start + from, start + to));
    let [first, second] = [on_a, on_b].map(|arc| Outline::new(vec![Part::arc(arc, 0.0)]));
    let way = Way {
        distance: first.nearest(&second, 1e9)?.distance,
        across: (on_a.mid, on_b.mid),
    };
    Some((t.radius * (to - from), way, Vec::new()))
}

/// A part of an arc.
fn stretch(sweep: &Sweep, from: f64, to: f64) -> Arc3 {
    let at = |angle: f64| {
        let (sin, cos) = angle.sin_cos();
        let along = |middle: f64, share: f64| (middle + sweep.radius * share).round() as Nm;
        Point::new(along(sweep.cx, cos), along(sweep.cy, sin))
    };
    Arc3 {
        start: at(from),
        mid: at((from + to) / 2.0),
        end: at(to),
    }
}

/// A thousandth of a degree.
const SMALLEST_TURN: f64 = 0.001 * std::f64::consts::PI / 180.0;

/// Whether other copper lies between two tracks. What one of them leads to does not count.
fn is_blocked(scene: &Scene, tracks: [Placed; 2], across: Side, ends: &[Point]) -> bool {
    let line = Outline::new(vec![Part::new(Core::Line(across.0, across.1), 0.0)]);
    let nets: Vec<NetId> = tracks.iter().map(|(_, t)| t.net).collect();
    let mut near = scene.layer(tracks[0].1.layer).near(&line.bounds, 0);
    near.any(|entry| {
        let is_joined = match scene.item(entry.id) {
            _ if tracks.iter().any(|(id, _)| *id == entry.id) => true,
            Some(item @ (Item::Track(_) | Item::Via(_))) if ends.is_empty() => {
                item.net(scene.board).is_some_and(|net| nets.contains(&net))
            }
            Some(Item::Track(_) | Item::Via(_)) => ends.iter().any(|&end| entry.outline.contains(end)),
            Some(Item::Pad(..)) => tracks.iter().any(|(_, track)| leaves(track, &entry.outline)),
            _ => false,
        };
        !is_joined && entry.outline.touches(&line)
    })
}

/// Whether a track has just one end on a pad.
fn leaves(track: &Track, pad: &Outline) -> bool {
    let (start, end) = match track.shape {
        TrackShape::Line { start, end } => (start, end),
        TrackShape::Arc(arc) => (arc.start, arc.end),
    };
    pad.contains(start) != pad.contains(end)
}
