//! Taking actions on a draft, taking them back, and taking them again on another board.

mod common;

use std::sync::{Arc, atomic::AtomicBool};

use common::{draft, of, sketch, take};
use ecad_actions::{Draft, Size, Watch, find};
use ecad_edit::{History, Outcome};
use ecad_model::*;
use ecad_route::radius_of;
use serde_json::{Value, json};

#[test]
fn nets_are_routed_and_taken_away_again() {
    let mut draft = draft();
    assert_eq!(Size::of(draft.board()).open, 3);
    let done = take(&mut draft, "route_nets", json!({})).unwrap();
    assert!(done.said.starts_with("Routed 3 connections: "), "{}", done.said);
    let routed = Size::of(draft.board());
    assert_eq!(routed.open, 0);
    assert!(routed.tracks > mm(36.), "{routed:?}");

    take(&mut draft, "unroute", json!({ "nets": "2" })).unwrap();
    assert_eq!(Size::of(draft.board()).open, 1);
    assert_eq!(draft.undo().unwrap().kind.name, "unroute");
    assert_eq!(Size::of(draft.board()), routed);
    draft.undo().unwrap();
    assert!(draft.undo().is_none());
    assert_eq!(draft.board().tracks.len(), 0);
    assert!(draft.commands().is_empty());
}

#[test]
fn routing_takes_a_time_within_bounds() {
    let mut draft = draft();
    let why = take(&mut draft, "route_nets", json!({ "minutes": 0 })).unwrap_err();
    assert_eq!(why, "minutes has to be a number from 0.5 to 120, and is 0.");
    take(&mut draft, "route_nets", json!({ "minutes": 0.5 })).unwrap();
    assert_eq!(Size::of(draft.board()).open, 0);
}

#[test]
fn vias_in_pads_are_said_with_what_they_ask_of_the_maker() {
    let said = |cover: Cover, in_pad: bool| {
        let mut board = common::board();
        Arc::make_mut(&mut board.via_rules).of_mut(ViaKind::Through).cover = cover;
        // Pads of the usual size have no room for a via that keeps to them.
        for part in Arc::make_mut(&mut board.footprints) {
            let part = Arc::make_mut(part);
            part.pads.iter_mut().for_each(|pad| pad.size = (mm(1.), mm(1.)));
        }
        let mut draft = Draft::new(of(board)).unwrap();
        take(&mut draft, "fan_out", json!({ "part": "U1", "in_pad": in_pad }))
            .unwrap()
            .said
    };
    let filled = Cover {
        filled: Some(true),
        capped: Some(true),
        ..Cover::default()
    };
    let open = said(Cover::default(), true);
    assert!(
        open.contains(" 3 vias are in pads and not set to be filled and capped"),
        "{open}"
    );
    let closed = said(filled, true);
    assert!(closed.contains(" 3 vias are in pads, filled and capped"), "{closed}");
    let beside = said(Cover::default(), false);
    assert!(!beside.contains("filled"), "{beside}");
}

#[test]
fn the_corners_of_nets_are_rounded() {
    let mut draft = draft();
    let none = take(&mut draft, "round_corners", json!({ "nets": ["1"] })).unwrap_err();
    assert_eq!(none, "No sharp corners between these tracks.");
    take(&mut draft, "route_nets", json!({})).unwrap();
    let nets = json!(["1", "2", "3"]);
    take(&mut draft, "round_corners", json!({ "nets": nets })).unwrap();
    let radii = |draft: &Draft| draft.board().tracks.iter().filter_map(radius_of).collect::<Vec<Nm>>();
    assert!(!radii(&draft).is_empty());
    assert_eq!(Size::of(draft.board()).open, 0);
    take(&mut draft, "round_corners", json!({ "nets": nets, "radius_mm": 0.2 })).unwrap();
    assert!(
        radii(&draft).iter().any(|radius| (radius - mm(0.2)).abs() < 100),
        "{:?}",
        radii(&draft)
    );
    take(&mut draft, "round_corners", json!({ "nets": nets, "radius_mm": 0 })).unwrap();
    assert!(radii(&draft).is_empty());
}

#[test]
fn an_area_is_filled_after_each_action() {
    let mut draft = draft();
    let area = json!({ "net": "2", "layers": ["L0", "L3"] });
    let done = take(&mut draft, "add_area", area.clone()).unwrap();
    assert_eq!(done.said, "Added an area of 2 on L0, L3.");
    assert_eq!(Size::of(draft.board()).open, 2);
    assert!(!draft.board().zones[0].fills.is_empty());
    let again = take(&mut draft, "add_area", area).unwrap_err();
    assert_eq!(again, "2 has an area on L0 already.");

    // Nothing joins the area on the last layer yet, so it has no copper there until it is stitched.
    let is_filled = |draft: &Draft| draft.board().zones[0].fills.iter().any(|fill| fill.layer == LayerId(3));
    assert!(!is_filled(&draft));
    take(&mut draft, "stitch", json!({ "net": "2", "pitch_mm": 3 })).unwrap();
    let vias = draft.board().vias.iter().filter(|via| via.net == NetId(2));
    assert!(vias.count() > 10 && is_filled(&draft));
}

#[test]
fn single_vias_go_where_they_are_wanted_and_those_without_room_are_named() {
    let mut draft = Draft::new(of(common::board())).unwrap();
    let pad = {
        let part = &draft.board().footprints[0];
        ecad_rules::shape::pad_centre(&part.pads[0], &part.place)
    };
    let at = json!([[0, 0], [0.2, 0], [to_mm(pad.x), to_mm(pad.y)]]);
    let done = take(&mut draft, "stitch", json!({ "net": "2", "at_mm": at })).unwrap();
    assert_eq!(done.said, "Placed 1 via.");
    assert_eq!(done.left.len(), 2, "{:?}", done.left);
    let [via] = &draft.board().vias[..] else {
        panic!("{:?}", draft.board().vias)
    };
    assert_eq!((via.at, via.net), (Point::new(0, 0), NetId(2)));
    assert!(take(&mut draft, "stitch", json!({ "net": "2", "at_mm": [[0, 0]] })).is_err());
    assert!(take(&mut draft, "stitch", json!({ "net": "2", "at_mm": [] })).is_err());
}

#[test]
fn parts_go_to_their_places_and_locked_ones_stay() {
    let mut board = common::board();
    Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[1]).locked = true;
    let mut draft = Draft::new(of(board)).unwrap();
    let parts = json!([
        { "part": "U1", "x_mm": -7, "y_mm": 1.5, "angle": 90, "side": "back" },
        { "part": "U2", "x_mm": 0, "y_mm": 0 },
    ]);
    let done = take(&mut draft, "move_parts", json!({ "parts": parts })).unwrap();
    assert_eq!(
        (done.said.as_str(), &done.left[..]),
        (
            "Moved U1. Estimated tracks 46 mm, before 48 mm. 0 crossings, before 3. The busiest part of the board needs 9% of \
             its room for tracks.",
            &["Locked: U2".to_owned()][..]
        )
    );
    let [moved, kept] = &draft.board().footprints[..] else {
        panic!()
    };
    assert_eq!(
        (moved.place.at, moved.place.angle, moved.side),
        (sketch::at((-7., 1.5)), 90., Side::Bottom)
    );
    assert_eq!(kept.place.at, sketch::at((6., 0.)));
    draft.undo().unwrap();
    assert_eq!(draft.board().footprints[0].place.at, sketch::at((-6., 0.)));
}

#[test]
fn tracks_go_with_the_parts_that_they_led_to() {
    for (tool, given) in [
        (
            "move_parts",
            json!({ "parts": [{ "part": "U1", "x_mm": -7, "y_mm": 4 }] }),
        ),
        ("place_parts", json!({ "parts": ["U1"] })),
    ] {
        let mut draft = draft();
        take(&mut draft, "route_nets", json!({})).unwrap();
        let done = take(&mut draft, tool, given).unwrap();
        assert!(done.said.contains(" that led to where the parts were"), "{}", done.said);
        assert!(done.said.ends_with("route again."));
        let loose = ecad_connect::Connectivity::new(draft.board()).loose_ends();
        assert!(loose.is_empty(), "{tool}: {loose:?}");
        // Taken back with the move, in one step.
        draft.undo().unwrap();
        assert!(!draft.board().tracks.is_empty());
    }
}

#[test]
fn a_connector_is_put_at_an_edge_looking_out() {
    let mut board = common::board();
    let layers = Arc::make_mut(&mut board.layers);
    let fab = LayerId(layers.len() as u8);
    for (name, side) in [("F.Fab", Side::Top), ("B.Fab", Side::Bottom)] {
        layers.push(Layer {
            name: name.into(),
            title: None,
            kind: LayerKind::Fab,
            side,
        });
    }
    // Its body reaches 3 mm up from pads in a row, and 1 mm down.
    let part = Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[0]);
    part.pads = [-2., 0., 2.].map(|x| sketch::pad(1, (x, 0.))).into();
    let corners = [(-3., -3.), (3., -3.), (3., 1.), (-3., 1.), (-3., -3.)];
    let line = |ends: &[sketch::At]| sketch::line(fab.0, 0, ends[0], ends[1]);
    part.shapes = corners.windows(2).map(line).collect();
    for (side, edge, along, place) in [
        ("front", "top", "x_mm", (4., -7.)),
        ("front", "right", "y_mm", (7., 4.)),
        ("back", "bottom", "x_mm", (4., 7.)),
        ("back", "left", "y_mm", (-7., 4.)),
        ("back", "right", "y_mm", (7., 4.)),
    ] {
        let mut draft = Draft::new(of(board.clone())).unwrap();
        let mut to = json!({ "part": "U1", "side": side, "edge": edge });
        to[along] = json!(4);
        take(&mut draft, "move_parts", json!({ "parts": [to] })).unwrap();
        let part = &draft.board().footprints[0];
        assert_eq!(part.place.at, sketch::at(place), "{edge}, {side}");
        // The pads stand along the edge.
        let across = |pad: &Pad| match part.place.apply(pad.at) {
            at if along == "x_mm" => at.y,
            at => at.x,
        };
        let in_line = part
            .pads
            .iter()
            .all(|pad| (across(pad) - across(&part.pads[0])).abs() < 10);
        assert!(in_line, "{edge}, {side}");
    }
}

#[test]
fn a_draft_is_taken_over_as_one_step() {
    let mut draft = draft();
    take(&mut draft, "route_nets", json!({})).unwrap();
    let parts = json!([{ "part": "U1", "x_mm": -7, "y_mm": 0 }]);
    take(&mut draft, "unroute", json!({ "nets": ["1", "3"] })).unwrap();
    take(&mut draft, "move_parts", json!({ "parts": parts })).unwrap();
    take(&mut draft, "route_nets", json!({})).unwrap();

    let mut history = History::new(draft.from().board.clone());
    let mut outcomes: Vec<Outcome> = Vec::new();
    for command in draft.commands() {
        let board = outcomes.last().map_or(history.board(), |last| &last.board);
        outcomes.push(command.on(board).unwrap());
    }
    history.apply_as_one(&outcomes, "Accept draft");
    let same = |a: &Board, b: &Board| (&a.tracks, &a.vias, &a.footprints) == (&b.tracks, &b.vias, &b.footprints);
    assert!(same(history.board(), draft.board()));
    history.undo().unwrap();
    assert!(same(history.board(), &draft.from().board) && history.undo().is_none());
    history.redo().unwrap();
    assert!(same(history.board(), draft.board()));
}

#[test]
fn the_same_is_done_on_a_board_that_changed_since() {
    let mut draft = draft();
    take(&mut draft, "route_nets", json!({ "nets": ["1"] })).unwrap();
    let mut board = common::board();
    Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[1]).place.at = sketch::at((4., 2.));
    let again = draft.again(of(board.clone()), Watch::default()).unwrap();
    assert_eq!((again.steps().len(), Size::of(again.board()).open), (1, 2));
    assert_eq!(again.from().board.footprints[1].place.at, sketch::at((4., 2.)));

    Arc::make_mut(&mut board.nets)[1].name = "other".into();
    let why = draft.again(of(board), Watch::default()).err().unwrap();
    assert_eq!(why, "route_nets: There is no net 1. Use find to look for it.");
}

#[test]
fn what_is_stopped_changes_nothing() {
    let mut draft = draft();
    let stop = AtomicBool::new(true);
    let watch = Watch {
        stop: Some(&stop),
        ..Watch::default()
    };
    let area = json!({ "net": "2", "layers": "L0" });
    let why = draft.take(find("add_area").unwrap(), &area, watch).unwrap_err();
    assert_eq!(why, "Stopped. Nothing was changed.");
    assert!(draft.board().zones.is_empty() && draft.steps().is_empty());
}

#[test]
fn teardrops_that_are_there_are_not_added_again() {
    let mut draft = draft();
    take(&mut draft, "route_nets", json!({})).unwrap();
    let done = take(&mut draft, "add_teardrops", json!({})).unwrap();
    assert!(done.said.starts_with("Added "), "{}", done.said);
    let again = take(&mut draft, "add_teardrops", json!({})).unwrap_err();
    assert_eq!(again, "The teardrops here are up to date already.");
    // A track laid another way needs them anew.
    take(&mut draft, "unroute", json!({ "nets": "2" })).unwrap();
    assert!(take(&mut draft, "add_teardrops", json!({})).is_ok());
}

#[test]
fn names_are_placed_on_the_silkscreen_and_what_could_not_be_is_said() {
    let given = |parts: Value| json!({ "parts": parts, "references": "shown" });
    let mut draft = common::draft_with_names();
    let done = take(&mut draft, "place_names", given(json!(["U1"]))).unwrap();
    assert_eq!(done.said, "Placed 1 reference.");
    let name = |draft: &Draft, part: usize| draft.board().footprints[part].properties[0].text.clone().unwrap();
    assert_ne!(name(&draft, 0), name(&draft, 1));
    assert_eq!(
        take(&mut draft, "place_names", json!({ "references": "shown" }))
            .unwrap()
            .said,
        "Placed 1 reference."
    );
    let refused = [
        (json!({ "references": "shown" }), "The silkscreen is clear already."),
        (given(json!([])), "parts is empty. Leave it out for all of them."),
        (given(json!(["U9"])), "There is no part U9. There are U1, U2."),
    ];
    for (given, why) in refused {
        assert_eq!(take(&mut draft, "place_names", given).unwrap_err(), why);
    }
    // None of the parts of the other board has a text for its name.
    let none = take(&mut common::draft(), "place_names", json!({})).unwrap_err();
    assert_eq!(
        none,
        "Nothing to place. The references are hidden, locked or not on the silkscreen."
    );
}

#[test]
fn nets_are_routed_as_their_class_says() {
    let mut draft = draft();
    let power = json!({ "class": "Power", "nets": ["2"], "track_mm": 0.6 });
    let done = take(&mut draft, "set_net_class", power).unwrap();
    assert_eq!(done.said, "Class Power: track width 0.6 mm, 1 net.");
    take(&mut draft, "route_nets", json!({})).unwrap();
    for track in draft.board().tracks.iter() {
        let width = if track.net == NetId(2) { mm(0.6) } else { mm(0.2) };
        assert_eq!(track.width, width, "{track:?}");
    }
    // The class is there now, and keeps what isn't given again.
    let done = take(
        &mut draft,
        "set_net_class",
        json!({ "class": "Power", "clearance_mm": 0.3 }),
    )
    .unwrap();
    assert_eq!(done.said, "Class Power: clearance 0.3 mm.");
    let class = draft.board().net_settings.class("Power").unwrap();
    assert_eq!(
        (class.values.track_width, class.values.clearance),
        (Some(mm(0.6)), Some(mm(0.3)))
    );
    // The same steps fit the board they began from.
    let mut history = History::new(draft.from().board.clone());
    for command in draft.commands() {
        history.apply(&command).unwrap();
    }
    assert_eq!(history.board().net_settings, draft.board().net_settings);
    let refused = take(
        &mut draft,
        "set_net_class",
        json!({ "class": "Power", "via_mm": 0.3, "hole_mm": 0.4 }),
    );
    assert_eq!(refused.unwrap_err(), "The via drill must be smaller than the via.");
    assert!(take(&mut draft, "set_net_class", json!({ "class": "Power" })).is_err());
}

#[test]
fn an_outline_takes_the_place_of_the_one_before() {
    let mut draft = draft();
    let to = json!({ "width_mm": 30, "height_mm": 25, "radius_mm": 2 });
    let done = take(&mut draft, "set_outline", to).unwrap();
    assert_eq!(
        done.said,
        "Drew an outline of 30 mm by 25 mm, from (-10 mm, -10 mm) to (20 mm, 15 mm)."
    );
    let [outline] = &draft.board().shapes[..] else {
        panic!("{:?}", draft.board().shapes)
    };
    let (a, b) = (sketch::at((-10., -10.)), sketch::at((20., 15.)));
    assert_eq!(outline.kind, ShapeKind::Rect { a, b, radius: mm(2.) });
    let refused = take(
        &mut draft,
        "set_outline",
        json!({ "width_mm": 30, "height_mm": 5, "radius_mm": 3 }),
    );
    assert_eq!(refused.unwrap_err(), "radius_mm is more than half the shorter side.");

    let mut bare = common::board();
    bare.shapes = Vec::new().into();
    let mut draft = Draft::new(of(bare)).unwrap();
    let to_edge = json!({ "parts": [{ "part": "U1", "edge": "left" }] });
    let refused = take(&mut draft, "move_parts", to_edge).unwrap_err();
    assert_eq!(refused, "The board has no outline. Draw one with set_outline.");
}

#[test]
fn areas_at_the_edge_of_the_board_go_along_with_it() {
    let mut draft = draft();
    take(&mut draft, "add_area", json!({ "net": "2", "layers": ["L0"] })).unwrap();
    let before = draft.board().clone();
    let to = json!({ "width_mm": 40, "height_mm": 25 });
    let done = take(&mut draft, "set_outline", to).unwrap();
    assert!(
        done.said.ends_with(" The copper area at its edge goes along."),
        "{}",
        done.said
    );
    let round = |draft: &Draft| Rect::around(draft.board().zones[0].outline.concat());
    let expected = Rect::around([(-9.6, -9.6), (29.6, 14.6)].map(sketch::at));
    assert_eq!(
        (round(&draft), draft.board().zones[0].outline.concat().len()),
        (expected, 4)
    );

    let after = draft.board().clone();
    // Round corners and cut-outs as well.
    let mut shaped = Draft::new(of(after.clone())).unwrap();
    let cutout = json!([[0, 0], [4, 0], [4, 4], [0, 4]]);
    let to = json!({ "width_mm": 40, "height_mm": 25, "radius_mm": 6, "cutouts_mm": [cutout] });
    take(&mut shaped, "set_outline", to).unwrap();
    let outline = &shaped.board().zones[0].outline;
    assert_eq!((round(&shaped), outline.len()), (expected, 2));
    let corner = outline[0].iter().map(|p| p.distance(sketch::at((-4., -4.))));
    assert!((corner.fold(f64::MAX, f64::min) - 5.6e6).abs() < 10e3);

    // One that only reaches the left side stays as wide as it was, and a locked one stays.
    let strip = |right: f64| {
        vec![
            [(-9.5, -5.), (right, -5.), (right, 0.), (-9.5, 0.)]
                .map(sketch::at)
                .to_vec(),
        ]
    };
    let mut board = before.clone();
    Arc::make_mut(&mut Arc::make_mut(&mut board.zones)[0]).outline = strip(0.);
    assert!(ecad_actions::areas_follow(&board, &after).is_none());
    let mut locked = before;
    Arc::make_mut(&mut Arc::make_mut(&mut locked.zones)[0]).locked = true;
    assert!(ecad_actions::areas_follow(&locked, &after).is_none());
}

/// The small board with an area of net 2 on the top and a track of net 1 beside the pad of U1 on it, across two of its
/// four spokes, with another across a third.
fn with_a_starved_pad() -> Board {
    let mut board = common::board();
    let across = [((-5.1, -2.), (-5.1, 2.)), ((-7.5, 0.9), (-5.1, 0.9))];
    let across = across.map(|(from, to)| sketch::track(1, 0, from, to));
    board.tracks = Arc::new(across.to_vec());
    board
}

#[test]
fn a_pad_gets_the_thermal_spokes_it_lacks_in_one_step() {
    let mut draft = Draft::new(of(with_a_starved_pad())).unwrap();
    let none = take(&mut draft, "add_thermal_spokes", json!({})).unwrap_err();
    assert_eq!(none, "No copper areas on this board.");
    take(&mut draft, "add_area", json!({ "net": "2", "layers": ["L0"] })).unwrap();
    let before = draft.board().tracks.len();
    let done = take(&mut draft, "add_thermal_spokes", json!({})).unwrap();
    assert_eq!((done.said.as_str(), done.left.len()), ("Mended 1 pad.", 0));
    assert_eq!(draft.board().tracks.len(), before + 1);
    let again = take(&mut draft, "add_thermal_spokes", json!({})).unwrap().said;
    assert_eq!(again, "No pads lack thermal spokes.");
    draft.undo().unwrap();
    assert_eq!(draft.board().tracks.len(), before);
}

#[test]
fn a_pad_with_no_room_for_more_spokes_is_named_unless_tracks_may_move() {
    let mut board = with_a_starved_pad();
    // The spoke at the corner stays, and nothing fits either side of it.
    let rest = [((-6., -0.9), (-5.1, -0.9)), ((-6.9, 0.9), (-6.9, 0.))];
    let rest = rest.map(|(from, to)| sketch::track(1, 0, from, to));
    Arc::make_mut(&mut board.tracks).extend(rest);
    let mut draft = Draft::new(of(board)).unwrap();
    take(&mut draft, "add_area", json!({ "net": "2", "layers": ["L0"] })).unwrap();
    let done = take(&mut draft, "add_thermal_spokes", json!({ "move_tracks": false })).unwrap();
    assert_eq!(done.said, "No room for more at U1.1 on L0. Make room beside it.");
    assert!(done.commands.is_empty() && done.places[0].text.starts_with("U1.1 on L0:"));
    let done = take(&mut draft, "add_thermal_spokes", json!({})).unwrap();
    assert_eq!(done.said, "Mended 1 pad. Moved tracks of 1 to make room.");
}
