//! What is spare: tracks of no length, tracks and vias twice in one place, and vias in through pads of their net.
//!
//! As `TRACKS_CLEANER::cleanup`.

use std::collections::BTreeMap;

use ecad_model::{LayerId, LayerSet, PadKind, Point, TrackShape};

use super::{TidyKind, Work, ends};
use crate::teardrops::{contains, pad_ring};

pub(super) fn vias(work: &mut Work) {
    twice_vias(work);
    vias_in_pads(work);
}

pub(super) fn no_length(work: &mut Work) {
    let mut kept = Vec::with_capacity(work.tracks.len());
    for (track, from) in std::mem::take(&mut work.tracks) {
        let (start, end) = ends(&track);
        if start == end && !track.locked {
            work.note(TidyKind::NoLength, start, Some(track.layer));
        } else {
            kept.push((track, from));
        }
    }
    work.tracks = kept;
}

/// Of straight tracks with the same ends, width and layer, the last stays, or the last that is locked, as KiCad
/// removes the one it looks from when it finds another.
pub(super) fn twice_tracks(work: &mut Work) {
    let mut alike: BTreeMap<(LayerId, i64, Point, Point), Vec<usize>> = BTreeMap::new();
    for (n, (track, _)) in work.tracks.iter().enumerate() {
        if let TrackShape::Line { start, end } = track.shape {
            let (a, b) = (start.min(end), start.max(end));
            alike.entry((track.layer, track.width, a, b)).or_default().push(n);
        }
    }
    let mut gone = Vec::new();
    for same in alike.values().filter(|same| same.len() > 1) {
        let keeper = same
            .iter()
            .copied()
            .rfind(|&n| work.tracks[n].0.locked)
            .unwrap_or(same[same.len() - 1]);
        gone.extend(
            same.iter()
                .copied()
                .filter(|&n| n != keeper && !work.tracks[n].0.locked),
        );
    }
    gone.sort_unstable();
    for &n in gone.iter().rev() {
        let (track, _) = work.tracks.remove(n);
        work.note(TidyKind::TwiceTrack, ends(&track).0, Some(track.layer));
    }
}

/// Of vias of one kind in one place between the same layers, the last stays, or the last that is locked. KiCad does
/// not ask for their nets.
fn twice_vias(work: &mut Work) {
    let mut alike: BTreeMap<(Point, u8, LayerId, LayerId), Vec<u32>> = BTreeMap::new();
    for (n, via) in work.board.vias.iter().enumerate() {
        alike
            .entry((via.at, via.kind as u8, via.span.0, via.span.1))
            .or_default()
            .push(n as u32);
    }
    let vias = work.board.vias.clone();
    for same in alike.values().filter(|same| same.len() > 1) {
        let keeper = same
            .iter()
            .copied()
            .rfind(|&n| vias[n as usize].locked)
            .unwrap_or(same[same.len() - 1]);
        for &n in same.iter().filter(|&&n| n != keeper && !vias[n as usize].locked) {
            work.gone_vias.push(n);
            work.note(TidyKind::TwiceVia, vias[n as usize].at, None);
        }
    }
}

/// A via in a through pad of its net that is on every copper layer joins nothing the pad does not.
fn vias_in_pads(work: &mut Work) {
    let copper: LayerSet = work.board.copper().collect();
    let first = work.board.copper().next().unwrap_or_default();
    let pads: Vec<_> = work
        .board
        .footprints
        .iter()
        .flat_map(|f| f.pads.iter().map(move |p| (p, f.place)))
        .filter(|(p, _)| p.kind == PadKind::Through && p.layers.0 & copper.0 == copper.0)
        .filter_map(|(p, place)| Some((p.net, pad_ring(&p.on(first), &place)?)))
        .collect();
    let vias = work.board.vias.clone();
    for (n, via) in vias.iter().enumerate() {
        let n = n as u32;
        let is_in = |(net, ring): &(_, Vec<Point>)| *net == via.net && contains(ring, via.at);
        if !via.locked && !work.gone_vias.contains(&n) && pads.iter().any(is_in) {
            work.gone_vias.push(n);
            work.note(TidyKind::ViaInPad, via.at, None);
        }
    }
    work.gone_vias.sort_unstable();
}
