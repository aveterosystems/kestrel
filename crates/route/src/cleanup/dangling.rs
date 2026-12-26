//! Tracks with an end that nothing meets go, and then those that this leaves loose, until there are none.
//!
//! As `TRACKS_CLEANER::deleteDanglingTracks`, with what leads nowhere found as `TestTrackEndpointDangling` does with
//! tracks in pads not let off.

use std::collections::BTreeSet;

use ecad_connect::{Connectivity, ItemId};

use super::{TidyKind, Work};

/// Whether any went.
pub(super) fn remove(work: &mut Work) -> bool {
    let mut any = false;
    loop {
        let board = work.now();
        let loose: BTreeSet<usize> = Connectivity::new(&board)
            .dangling_tracks()
            .into_iter()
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
