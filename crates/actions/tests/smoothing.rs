//! Smoothing tracks as an action, with what the design rule check says of it.

mod common;

use std::sync::Arc;

use common::{board, of, sketch, take};
use ecad_actions::Draft;
use ecad_model::*;
use serde_json::json;

/// The net 2 goes from U1 to U2 with a jog, and the net 1 round a square corner. Neither is locked or both are.
fn draft(locked: bool) -> Draft {
    let mut board = board();
    let jog = [(-6., 0.), (-2., 0.), (-1.9, 0.1), (2., 0.1), (2.1, 0.), (6., 0.)];
    let corner = [(-6., -3.), (-6., -8.), (0., -8.)];
    let legs = |net, places: &[sketch::At]| -> Vec<Track> {
        let legs = places.windows(2).map(|leg| sketch::track(net, 0, leg[0], leg[1]));
        legs.map(|track| Track { locked, ..track }).collect()
    };
    board.tracks = Arc::new([legs(2, &jog), legs(1, &corner)].concat());
    Draft::new(of(board)).unwrap()
}

#[test]
fn says_what_came_of_it_and_is_one_step() {
    let mut draft = draft(false);
    let before = draft.board().tracks.clone();
    let done = take(&mut draft, "smooth_tracks", json!({ "nets": ["2"] })).unwrap();
    assert!(
        done.said.starts_with("Smoothed 5 tracks. Corners: 4, now 0. "),
        "{}",
        done.said
    );
    assert_eq!(
        draft.board().tracks.len(),
        3,
        "one in place of five, and the other net stays"
    );
    let again = take(&mut draft, "smooth_tracks", json!({ "nets": ["2"] })).err();
    assert_eq!(again.as_deref(), Some("These tracks are smooth already."));
    draft.undo().unwrap();
    assert_eq!(draft.board().tracks, before);
    let all = take(&mut draft, "smooth_tracks", json!({})).unwrap();
    assert!(all.said.contains("Right angles: 1, now 0."), "{}", all.said);
}

#[test]
fn says_why_nothing_can_be_done() {
    let refused = |draft: &mut Draft, given| take(draft, "smooth_tracks", given).err().unwrap();
    assert_eq!(
        refused(&mut draft(true), json!({})),
        "These tracks are locked. Unlock them first."
    );
    assert_eq!(
        refused(&mut draft(false), json!({ "nets": ["3"] })),
        "No tracks to smooth."
    );
}

/// Three gaps at one via are too small, two as much as each other and the one between them less.
#[test]
fn faults_that_were_there_before_do_not_stop_it() {
    let mut board = draft(false).board().clone();
    let gaps = [
        ((4., 8.55), (6., 8.55)),
        ((4.41, 7.5), (4.41, 8.3)),
        ((5.55, 7.5), (5.55, 8.3)),
    ];
    let near = gaps.map(|(start, end)| sketch::track(1, 0, start, end));
    Arc::make_mut(&mut board.tracks).extend(near);
    board.vias = Arc::new(vec![sketch::via(3, (0, 3), (5., 8.))]);
    let mut draft = Draft::new(of(board)).unwrap();
    let done = take(&mut draft, "smooth_tracks", json!({ "nets": ["2"] })).unwrap();
    assert!(done.said.starts_with("Smoothed 5 tracks."), "{}", done.said);
}
