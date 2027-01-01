//! Tracks with an end that nothing meets go, and then those that this leaves loose, until there are none.
//!
//! As `TRACKS_CLEANER::deleteDanglingTracks`, with what leads nowhere found as `TestTrackEndpointDangling` does with
//! tracks in pads not let off. KiCad leaves a track that ends in an area. One from a via goes here as well when the via
//! stands in that same copper, as it only looks like something left over.

use std::collections::BTreeSet;

use ecad_connect::{Connectivity, End, ItemId};
use ecad_model::{Board, TrackShape};

use super::{TidyKind, Work, ends};
use crate::teardrops::encloses;

/// Whether any went.
pub(super) fn remove(work: &mut Work) -> bool {
    let mut any = false;
    loop {
        let board = work.now();
        let loose = Connectivity::new(&board).dangling_tracks().into_iter();
        let loose: BTreeSet<usize> = loose
            .chain(from_via_into_same_copper(&board))
            .filter_map(|end| match end.item {
                ItemId::Track(n) if !board.tracks[n].locked => {
                    work.note(TidyKind::Dangling, end.at, Some(board.tracks[n].layer));
                    Some(n)
                }
                _ => None,
            })
            .collect();
        if loose.is_empty() {
            return any;
        }
        for &n in loose.iter().rev() {
            work.tracks.remove(n);
        }
        any = true;
    }
}

/// Straight tracks from a via to where only the area meets them that the via stands in.
fn from_via_into_same_copper(board: &Board) -> Vec<End> {
    let mut bare = board.clone();
    bare.zones = Default::default();
    let loose = Connectivity::new(&bare).dangling_tracks();
    let is_spare = |end: &End| {
        let ItemId::Track(n) = end.item else { return false };
        let track = &board.tracks[n];
        let (a, b) = ends(track);
        let from = if a == end.at { b } else { a };
        let has_via = board.vias.iter().any(|via| via.net == track.net && via.at == from);
        let own = board.zones.iter().filter(|zone| zone.net == track.net);
        let mut fills = own
            .flat_map(|zone| &zone.fills)
            .filter(|fill| fill.layer == track.layer);
        let is_line = matches!(track.shape, TrackShape::Line { .. });
        is_line && has_via && fills.any(|fill| encloses(&fill.outline, a) && encloses(&fill.outline, b))
    };
    loose.into_iter().filter(is_spare).collect()
}
