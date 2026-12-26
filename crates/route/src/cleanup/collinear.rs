//! Two straight tracks in a line, of one width, that touch or overlap, become one when what met them still meets
//! the ends of the one.
//!
//! As `TRACKS_CLEANER::cleanup` with `testMergeCollinearSegments`, which goes on until there is nothing left to join.

use std::collections::BTreeSet;

use ecad_connect::{Connectivity, ItemId};
use ecad_model::{Board, Point, Track, TrackShape};

use super::{TidyKind, Work};
use crate::teardrops::cross;

pub(super) fn join(work: &mut Work) {
    while join_once(work) {}
}

/// Joins the pairs it finds, each track once. Whether it joined any.
fn join_once(work: &mut Work) -> bool {
    let board = work.now();
    let copper = Connectivity::new(&board);
    let (mut used, mut gone) = (BTreeSet::new(), Vec::new());
    for a in 0..board.tracks.len() {
        let first = &board.tracks[a];
        if used.contains(&a) || first.locked || !is_line(first) {
            continue;
        }
        let near: Vec<usize> = copper
            .joined_to(ItemId::Track(a))
            .into_iter()
            .filter_map(|id| match id {
                ItemId::Track(n) if n != a => Some(n),
                _ => None,
            })
            .collect();
        // A track that meets one of another width is left as it is, as where a track narrows between pads.
        if near.iter().any(|&n| board.tracks[n].width != first.width) {
            continue;
        }
        for &b in near.iter().filter(|&&b| b > a && !used.contains(&b)) {
            let second = &board.tracks[b];
            if second.locked || !is_line(second) || second.layer != first.layer || !in_line(first, second) {
                continue;
            }
            if let Some(joined) = joined(&board, &copper, (a, b)) {
                work.tracks[a] = (joined, None);
                gone.push(b);
                used.extend([a, b]);
                work.note(TidyKind::Joined, ends(second).0, Some(first.layer));
                break;
            }
        }
    }
    gone.sort_unstable();
    for &n in gone.iter().rev() {
        work.tracks.remove(n);
    }
    !gone.is_empty()
}

/// The one track that two in a line make, as long as everything else that met an end of either meets an end of it.
fn joined(board: &Board, copper: &Connectivity, (a, b): (usize, usize)) -> Option<Track> {
    let (first, second) = (&board.tracks[a], &board.tracks[b]);
    let (a0, a1) = ends(first);
    let (b0, b1) = ends(second);
    let points = [a0, a1, b0, b1];
    let mut met = [false; 4];
    for (n, track, own) in [(a, first, 0), (b, second, 2)] {
        let others = copper.joined_to(ItemId::Track(n));
        for other in others
            .into_iter()
            .filter(|&id| id != ItemId::Track(a) && id != ItemId::Track(b))
        {
            for i in own..own + 2 {
                met[i] |= meets(board, copper, other, points[i], track);
            }
        }
    }
    if met.iter().filter(|&&m| m).count() > 2 {
        return None;
    }
    let (start, end) = extent(first, &points);
    let kept = met.iter().zip(points).all(|(&m, p)| !m || p == start || p == end);
    kept.then_some(Track {
        shape: TrackShape::Line { start, end },
        ..*first
    })
}

/// Whether something meets a track at one of its ends: tracks and vias by having an end or their place there, as
/// `PCB_TRACK::IsPointOnEnds`, the rest by reaching within half the track's width, as `HitTest`.
fn meets(board: &Board, copper: &Connectivity, other: ItemId, at: Point, track: &Track) -> bool {
    match other {
        ItemId::Track(n) => {
            let (s, e) = ends(&board.tracks[n]);
            s == at || e == at
        }
        ItemId::Via(n) => board.vias[n].at == at,
        _ => copper.reaches(other, at, ((track.width + 1) / 2) as f64, track.layer),
    }
}

/// From the smallest to the largest corner of the four ends, along the first track's way, as KiCad finds it.
fn extent(first: &Track, points: &[Point; 4]) -> (Point, Point) {
    let (lo_x, hi_x) = (points.iter().map(|p| p.x).min(), points.iter().map(|p| p.x).max());
    let (lo_y, hi_y) = (points.iter().map(|p| p.y).min(), points.iter().map(|p| p.y).max());
    let (lo_x, hi_x, lo_y, hi_y) = (
        lo_x.unwrap_or(0),
        hi_x.unwrap_or(0),
        lo_y.unwrap_or(0),
        hi_y.unwrap_or(0),
    );
    let (s, e) = ends(first);
    if (s.x > e.x) == (s.y > e.y) {
        (Point::new(lo_x, lo_y), Point::new(hi_x, hi_y))
    } else {
        (Point::new(lo_x, hi_y), Point::new(hi_x, lo_y))
    }
}

/// Both ends of the second within a nanometre of the line through the first, as `SEG::ApproxCollinear`.
fn in_line(first: &Track, second: &Track) -> bool {
    let (a, b) = ends(first);
    let length = a.distance(b);
    let (c, d) = ends(second);
    length > 0.0 && [c, d].iter().all(|&p| (cross(b - a, p - a) / length).abs() <= 1.0)
}

fn is_line(track: &Track) -> bool {
    matches!(track.shape, TrackShape::Line { .. })
}

fn ends(track: &Track) -> (Point, Point) {
    super::ends(track)
}
