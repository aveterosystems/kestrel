//! Drawing single tracks by the places they are to go by.

mod common;

use std::sync::Arc;

use common::{board, draft, of, take};
use ecad_actions::{Draft, Size};
use ecad_model::*;
use serde_json::{Value, json};

/// The pads of the sketch, told apart by a number of their own.
fn numbered() -> Draft {
    let mut board = board();
    for part in Arc::make_mut(&mut board.footprints) {
        let pads = Arc::make_mut(part).pads.iter_mut().zip(1..);
        pads.for_each(|(pad, n)| pad.number = n.to_string().into());
    }
    Draft::new(of(board)).unwrap()
}

fn draw(draft: &mut Draft, from: &str, way: Value) -> String {
    let given = json!({ "tracks": [{ "from": from, "way": way }] });
    take(draft, "draw_tracks", given).unwrap().left.join("\n")
}

#[test]
fn a_track_goes_by_its_places_and_through_a_via_where_the_layer_changes() {
    let mut draft = numbered();
    let said = draw(
        &mut draft,
        "U1.1",
        json!([[-4, -3], [-2, -5], "L3", [4, -5], "L0", "U2.3"]),
    );
    assert!(
        said.contains(", 2 vias.") && said.ends_with("All of the net is joined."),
        "{said}"
    );
    let board = draft.board();
    assert_eq!((Size::of(board).open, board.vias.len()), (2, 2));
    assert_eq!(board.vias[0].at, Point::mm(-2., -5.));
    assert!(board.tracks.iter().any(|track| track.layer == LayerId(3)));
}

#[test]
fn one_that_cannot_get_there_is_not_drawn_and_says_what_is_in_the_way() {
    let mut draft = numbered();
    // On to the pad of another net, and right beside it.
    let other = draw(&mut draft, "U1.1", json!(["U2.1"]));
    assert!(
        other.contains("NOT DRAWN. U2.1 is on 3, and it starts on 1."),
        "{other}"
    );
    let beside = draw(&mut draft, "U1.1", json!([[-6, 0]]));
    assert!(
        beside.contains("NOT DRAWN") && beside.contains("U1.2 (2), needs 0.2 mm"),
        "{beside}"
    );
    let outside = draw(&mut draft, "U1.1", json!([[-14, 0]]));
    assert!(outside.contains("outside the board"), "{outside}");
    assert_eq!(draft.board().tracks.len(), 0);
    assert!(draft.steps().is_empty());
}

#[test]
fn the_others_of_a_list_are_drawn_each_round_those_before() {
    let mut draft = numbered();
    let tracks = json!([
        { "from": "U1.2", "way": ["U2.2"] },
        { "from": "U1.1", "way": ["U2.1"] },
        { "from": "U1.3", "way": [[-3, 3], "L3", [3, -3], "L0", "nearest"], "width_mm": 0.4 },
    ]);
    let done = take(&mut draft, "draw_tracks", json!({ "tracks": tracks })).unwrap();
    assert_eq!(done.said, "Drew 2 of 3 tracks.");
    assert_eq!(Size::of(draft.board()).open, 1);
    assert!(draft.board().tracks.iter().any(|track| track.width == mm(0.4)));
    assert!(done.look.is_some_and(|look| look.contains(Point::mm(-6., 3.))));
    draft.undo().unwrap();
    assert_eq!(draft.board().tracks.len(), 0);
}

#[test]
fn what_is_open_of_a_net_is_said_once_at_its_last_track() {
    let tracks = json!([
        { "from": "U1.1", "way": [[-7, -3]] },
        { "from": "U1.2", "way": ["U2.2"] },
        { "from": "U1.1", "way": [[-4, -3]] },
    ]);
    let done = take(&mut numbered(), "draw_tracks", json!({ "tracks": tracks })).unwrap();
    let says = |line: &String| {
        (
            line.contains("Still open on it: "),
            line.contains("All of the net is joined."),
        )
    };
    let said: Vec<_> = done.left.iter().map(says).collect();
    assert_eq!(said, [(false, false), (false, true), (true, false)], "{:?}", done.left);
}

#[test]
fn what_cannot_be_read_says_what_can() {
    let why = |tracks: Value| take(&mut draft(), "draw_tracks", json!({ "tracks": tracks })).unwrap_err();
    let no_place = why(json!([{ "from": "U1", "way": [[0, 0]] }]));
    assert_eq!(no_place, "U1 is no pad. Give one such as U1.3.");
    assert_eq!(
        why(json!([{ "from": [0, 0], "way": [] }])),
        "Each track needs way, a list of places and layers."
    );
    let no_layer = why(json!([{ "from": [0, 0], "way": ["L9"] }]));
    assert!(no_layer.starts_with("There is no copper layer L9."), "{no_layer}");
}
