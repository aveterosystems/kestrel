//! Areas of a shape of their own, rule areas, and cut-outs in the outline.

mod common;

use std::sync::Arc;

use common::{draft, of, sketch, take};
use ecad_actions::{Draft, Size, kept_clear::kept_clear};
use ecad_model::*;
use serde_json::{Value, json};

/// The box between two corners.
fn square((left, top): (f64, f64), (right, bottom): (f64, f64)) -> Value {
    json!([[left, top], [right, top], [right, bottom], [left, bottom]])
}

/// Rule areas of the board of a draft, with what is in them.
fn kept(draft: &Draft) -> Vec<String> {
    let kept = kept_clear(draft.board());
    kept.iter().map(|area| area.in_words(draft.board())).collect()
}

#[test]
fn an_area_within_a_plane_is_filled_first_whichever_comes_first() {
    let plane = json!({ "net": "2", "layers": "L0" });
    let own = json!({ "net": "3", "layers": "L0", "corners_mm": square((3., -5.), (8., -1.)) });
    for order in [[&plane, &own], [&own, &plane]] {
        let mut draft = draft();
        for area in order {
            take(&mut draft, "add_area", (*area).clone()).unwrap();
        }
        let zones = &draft.board().zones;
        let of_net = |net| zones.iter().find(|zone| zone.net == NetId(net)).unwrap();
        assert!(of_net(3).priority > of_net(2).priority);
        // U2's pad of net 3 is in it.
        assert!(!of_net(3).fills.is_empty());
        assert_eq!(of_net(3).outline[0].len(), 4);
        draft.undo().unwrap();
        assert_eq!(draft.board().zones.len(), 1);
        assert_eq!(draft.board().zones[0].priority, 0);
    }
    let mut draft = draft();
    let given = json!({ "net": "3", "layers": "L0", "corners_mm": square((3., -5.), (8., -1.)), "priority": 7 });
    take(&mut draft, "add_area", given).unwrap();
    assert_eq!(draft.board().zones[0].priority, 7);
}

#[test]
fn an_area_says_which_pads_it_joins_and_where_the_others_are() {
    let mut draft = draft();
    let area = |net: &str, from, to| json!({ "net": net, "layers": "L0", "corners_mm": square(from, to) });
    let done = take(&mut draft, "add_area", area("3", (3., -5.), (8., -1.))).unwrap();
    // All of 5 mm by 4 mm, as it has no spokes that would choke a current.
    assert_eq!(
        done.said,
        "Added an area of 3 on L0. It has 20 mm² of copper and joins U2.1. Not joined by it: U1.1 at x -6 mm, y 3 mm."
    );
    assert!(done.left.is_empty());
    assert_eq!(draft.board().zones[0].join, PadJoin::SpokesOnHoles);
    draft.undo().unwrap();
    let mut with_spokes = area("3", (3., -5.), (8., -1.));
    with_spokes["spokes"] = json!(true);
    take(&mut draft, "add_area", with_spokes).unwrap();
    assert_eq!(draft.board().zones[0].join, PadJoin::Spokes);

    let done = take(&mut draft, "add_area", area("3", (-1., -8.), (1., -6.))).unwrap();
    let nothing = "It has 4 mm² of copper and joins no pad of 3. Not joined by it: ";
    assert!(done.said.contains(nothing), "{}", done.said);

    // Narrower than copper is made.
    let done = take(&mut draft, "add_area", area("1", (0., 0.), (0.1, 5.))).unwrap();
    assert!(
        done.said.contains("It has no copper. Not joined by it: "),
        "{}",
        done.said
    );
    assert_eq!(done.left.len(), 1);
}

#[test]
fn a_rule_area_keeps_tracks_and_copper_out_and_says_what_is_in_it() {
    let mut draft = draft();
    let below = json!({
        "layers": "all", "corners_mm": square((-2., -9.), (2., 9.)), "forbids": ["tracks", "vias", "areas"],
    });
    let done = take(&mut draft, "add_area", below.clone()).unwrap();
    assert_eq!(
        done.said,
        "Added a rule area on L0, L1, L2, L3. It keeps out tracks, vias, copper areas."
    );
    assert!(done.left.is_empty());
    take(&mut draft, "add_area", json!({ "net": "2", "layers": ["L0"] })).unwrap();
    take(&mut draft, "route_nets", json!({})).unwrap();
    assert_eq!(
        kept(&draft),
        [
            "Drawn on the board: no tracks, vias, copper areas on every copper layer, x -2 to 2, y -9 to 9 mm. In it now: nothing"
        ]
    );

    // On a board that is routed already.
    let mut draft = common::draft();
    take(&mut draft, "add_area", json!({ "net": "2", "layers": ["L0"] })).unwrap();
    take(&mut draft, "route_nets", json!({ "nets": ["1", "3"] })).unwrap();
    let done = take(&mut draft, "add_area", below).unwrap();
    assert!(done.left[0].starts_with("In it already: "), "{:?}", done.left);
    assert!(kept(&draft)[0].contains(" track"), "{:?}", kept(&draft));
    assert!(!kept(&draft)[0].contains("mm² of copper"), "{:?}", kept(&draft));
}

#[test]
fn the_rule_area_of_a_footprint_is_found_and_named() {
    let mut board = common::board();
    let part = Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[0]);
    let own = ecad_edit::New::area(
        LayerSet::from_iter([LayerId(0), LayerId(3)]),
        NetId::NONE,
        vec![
            Point::mm(-8., -9.),
            Point::mm(-4., -9.),
            Point::mm(-4., -6.),
            Point::mm(-8., -6.),
        ],
        Some(Keepout {
            copper: true,
            ..Keepout::default()
        }),
    );
    let ecad_edit::New::Zone(zone) = own else { panic!() };
    part.zones.push(zone);
    let mut draft = Draft::new(of(board)).unwrap();
    take(&mut draft, "add_area", json!({ "net": "2", "layers": "all" })).unwrap();
    let said = kept(&draft);
    assert_eq!(said.len(), 1);
    assert!(
        said[0].starts_with("From the footprint of U1: no copper areas on L0, L3"),
        "{said:?}"
    );
    assert!(said[0].ends_with("In it now: nothing"), "{said:?}");
}

#[test]
fn an_area_is_removed_by_its_net_its_layer_or_a_place_in_it() {
    let mut draft = common::draft();
    let square = |x: f64| json!([[x, -9], [x + 4., -9], [x + 4., -5], [x, -5]]);
    for (x, layer) in [(-9., "L0"), (0., "L0"), (0., "L3")] {
        let given = json!({ "net": "2", "layers": [layer], "corners_mm": square(x) });
        take(&mut draft, "add_area", given).unwrap();
    }
    let none = take(&mut draft, "remove_area", json!({ "net": "2", "at_mm": [8, 8] })).unwrap_err();
    assert_eq!(
        none,
        "There is no such area of 2, or it is locked. It has 3 areas in all."
    );
    let mut left = |given: Value| {
        take(&mut draft, "remove_area", given).unwrap();
        draft.board().zones.len()
    };
    assert_eq!(left(json!({ "net": "2", "layer": "L3" })), 2);
    assert_eq!(left(json!({ "net": "2", "at_mm": [2, -7] })), 1);
    assert_eq!(left(json!({ "net": "2" })), 0);
}

#[test]
fn an_area_that_makes_no_sense_is_refused() {
    let mut draft = draft();
    let mut refused = |given| take(&mut draft, "add_area", given).unwrap_err();
    let box_ = square((-2., -9.), (2., 9.));
    let neither = "add_area needs net for copper, or forbids for a rule area.";
    assert_eq!(refused(json!({ "layers": "L0", "corners_mm": box_ })), neither);
    assert_eq!(
        refused(json!({ "layers": "L0", "net": "2", "forbids": ["vias"] })),
        neither
    );
    assert_eq!(
        refused(json!({ "layers": "L0", "forbids": ["vias"] })),
        "A rule area needs corners_mm."
    );
    assert_eq!(
        refused(json!({ "layers": "L0", "forbids": ["holes"], "corners_mm": box_ })),
        "forbids takes tracks, vias, areas, pads, parts, and not holes."
    );
    let of = |corners| json!({ "layers": "L0", "net": "2", "corners_mm": corners });
    assert_eq!(
        refused(of(square((12., 0.), (15., 5.)))),
        "The area is outside the board."
    );
    assert_eq!(
        refused(of(json!([[0, 0], [5, 0], [0, 5], [5, 5]]))),
        "corners_mm: The outline crosses itself."
    );
    assert_eq!(
        refused(of(json!([[0, 0], [5, 0]]))),
        "corners_mm: The outline has no area. It needs at least three corners."
    );
    assert!(refused(of(json!([[0, "a"]]))).starts_with("corners_mm takes corners as [x, y] in mm"));
    assert!(refused(json!({ "layers": "L0", "net": "2", "priority": -1 })).starts_with("priority has to be"));
}

#[test]
fn an_outline_of_any_shape_gets_cut_outs() {
    let mut draft = draft();
    // An L with a slot, and then a hole by itself.
    let shape = json!([[-10, -10], [10, -10], [10, 0], [4, 0], [4, 10], [-10, 10]]);
    let given = json!({ "corners_mm": shape, "cutouts_mm": [square((-3., -2.), (-2., 4.))] });
    let done = take(&mut draft, "set_outline", given).unwrap();
    assert_eq!(
        done.said,
        "Drew an outline of 20 mm by 20 mm, from (-10 mm, -10 mm) to (10 mm, 10 mm). It has 1 cut-out."
    );
    assert_eq!(draft.board().shapes.len(), 10);
    let done = take(
        &mut draft,
        "set_outline",
        json!({ "cutouts_mm": [square((0., 2.), (2., 4.))] }),
    )
    .unwrap();
    assert_eq!(done.said, "Added 1 cut-out to the outline.");
    assert_eq!(draft.board().shapes.len(), 14);
    // Copper keeps out of the holes and of the corner that isn't there.
    take(&mut draft, "add_area", json!({ "net": "2", "layers": "L0" })).unwrap();
    let board = draft.board();
    let copper = |from: sketch::At, to: sketch::At| {
        let (a, b) = (sketch::at(from), sketch::at(to));
        let ring = vec![a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)];
        ecad_fill::copper_inside(board, &vec![ring], LayerId(0))
    };
    assert_eq!(copper((-3., -2.), (-2., 4.)), 0.);
    assert_eq!(copper((5., 1.), (9., 9.)), 0.);
    assert!(copper((-9., -9.), (-7., -7.)) > 0.);

    let mut refused = |given| take(&mut draft, "set_outline", given).unwrap_err();
    let outside = "A cut-out has to lie within the outline";
    for corners in [
        // In the corner that isn't there, over the edge, along it, and over the slot.
        square((5., 5.), (8., 8.)),
        square((9., -5.), (12., -3.)),
        square((8., -5.), (10., -3.)),
        square((-4., 0.), (-1., 1.)),
    ] {
        assert!(refused(json!({ "cutouts_mm": [corners] })).starts_with(outside));
    }
    assert_eq!(
        refused(json!({ "width_mm": 20, "corners_mm": shape })),
        "Give corners_mm, or width_mm and height_mm."
    );
    assert_eq!(refused(json!({ "width_mm": 20 })), "set_outline needs height_mm.");
    draft.undo().unwrap();
    draft.undo().unwrap();
    draft.undo().unwrap();
    assert_eq!(Size::of(draft.board()), Size::of(common::draft().board()));
    assert_eq!(draft.board().shapes.len(), 4);
}
