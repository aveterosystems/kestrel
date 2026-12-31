//! Areas for supplies: which nets get one, on which layer, and what routing does with them.

mod common;

use std::sync::Arc;

use common::{of, sketch, take};
use ecad_actions::{Draft, Size, path_wants_areas};
use ecad_model::*;
use serde_json::{Value, json};

/// J1 feeds the regulator U1 with 5 V, and that U2 and U3 with 3.3 V. J1 and U3 also have a signal. All in a row, on four
/// layers.
fn board() -> Board {
    let mut board = common::board();
    let names = ["", "+5V", "+3V3", "GND", "SDA"];
    let net = |name: &str| Net {
        name: name.into(),
        class: 0,
    };
    board.nets = Arc::new(names.map(net).to_vec());
    board.footprints = Arc::new(vec![
        part("J1", (-8., 0.), &[(1, "passive"), (3, "passive"), (4, "passive")]),
        part("U1", (-4., 0.), &[(1, "power_in"), (3, "power_in"), (2, "power_out")]),
        part("U2", (0., 4.), &[(2, "power_in"), (3, "power_in")]),
        part(
            "U3",
            (8., 0.),
            &[(2, "power_in"), (3, "power_in"), (4, "bidirectional")],
        ),
        part("C1", (-6., -3.), &[(1, "passive"), (3, "passive")]),
        part("C2", (-2., 6.), &[(2, "passive"), (3, "passive")]),
    ]);
    board
}

/// With pads 2 mm apart from top to bottom.
fn part(reference: &str, place: sketch::At, pins: &[(u32, &str)]) -> Arc<Footprint> {
    let pads = pins.iter().enumerate().map(|(n, &(net, kind))| Pad {
        number: (n + 1).to_string().into(),
        pin_type: kind.into(),
        ..sketch::pad(net, (0., 2. * n as f64))
    });
    Arc::new(Footprint {
        properties: vec![Property {
            name: "Reference".into(),
            value: reference.into(),
            text: None,
        }],
        uuid: reference.into(),
        ..sketch::part(place, pads.collect())
    })
}

/// With what each part takes from its supply, in amps.
fn draft(board: Board, takes: &[(&str, &str, f64)]) -> Draft {
    let mut draft = Draft::new(of(board)).unwrap();
    let load =
        |(part, net, amps): &(&str, &str, f64)| json!({ "part": part, "net": net, "amps": amps, "source": "user" });
    let loads: Vec<_> = takes.iter().map(load).collect();
    if !loads.is_empty() {
        take(&mut draft, "set_loads", json!({ "loads": loads })).unwrap();
    }
    draft
}

const LOADS: [(&str, &str, f64); 3] = [("U1", "+5V", 1.), ("U2", "+3V3", 0.1), ("U3", "+3V3", 0.8)];

/// The net and the layer of each area, by name.
fn areas(draft: &Draft) -> Vec<(String, u8)> {
    let board = draft.board();
    let of_area = |zone: &Arc<Zone>| {
        (
            board.nets[zone.net.0 as usize].name.to_string(),
            zone.layers.iter().next().unwrap().0,
        )
    };
    board.zones.iter().map(of_area).collect()
}

fn pair(net: &str, layer: u8) -> (String, u8) {
    (net.to_owned(), layer)
}

#[test]
fn supplies_with_enough_current_get_areas_in_one_step() {
    let mut draft = draft(board(), &LOADS);
    let done = take(&mut draft, "add_supply_areas", json!({})).unwrap();
    assert_eq!(done.said, "Added areas of +5V on L0, +3V3 on L0.");
    assert_eq!(areas(&draft), [pair("+5V", 0), pair("+3V3", 0)]);
    let zones = &draft.board().zones;
    assert!(
        zones
            .iter()
            .all(|zone| zone.join == PadJoin::SpokesOnHoles && zone.clearance == mm(0.2))
    );
    assert!(zones.iter().all(|zone| zone.fills.len() == 1), "each is one piece");
    let why = take(&mut draft, "add_supply_areas", json!({})).unwrap_err();
    assert!(why.starts_with("No supply needs an area."), "they are there: {why}");
    draft.undo().unwrap();
    assert_eq!(areas(&draft), []);
}

#[test]
fn a_small_current_is_left_to_tracks_unless_it_is_asked_for() {
    let mut draft = draft(board(), &[("U1", "+5V", 1.), ("U2", "+3V3", 0.1), ("U3", "+3V3", 0.1)]);
    take(&mut draft, "add_supply_areas", json!({})).unwrap();
    assert_eq!(areas(&draft), [pair("+5V", 0)]);
    let given = json!({ "nets": ["+3V3"], "layer": "L3", "clearance_mm": 0.3 });
    take(&mut draft, "add_supply_areas", given).unwrap();
    assert_eq!(areas(&draft), [pair("+5V", 0), pair("+3V3", 3)]);
    assert_eq!(draft.board().zones[1].clearance, mm(0.3));
}

/// Walls leave a way of 3 mm, with the pad of a capacitor in the middle of it. Spokes there would choke the current.
#[test]
fn a_capacitor_in_the_way_of_the_current_is_joined_solid() {
    let mut board = board();
    let wall = |y: f64| (-6..7).map(move |x| part("R1", (f64::from(x), y), &[(4, "passive")]));
    let ends = [
        part("J1", (-8.5, 0.), &[(1, "passive")]),
        part("U1", (8.5, 0.), &[(1, "power_in")]),
        part("C1", (0., 0.), &[(1, "passive"), (4, "passive")]),
    ];
    board.footprints = Arc::new(ends.into_iter().chain(wall(-2.2)).chain(wall(2.2)).collect());
    let mut draft = draft(board, &[("U1", "+5V", 2.)]);
    take(&mut draft, "add_supply_areas", json!({ "nets": ["+5V"] })).unwrap();
    assert_eq!(draft.board().footprints[2].pads[0].joining.join, Some(PadJoin::Solid));
}

#[test]
fn it_says_so_where_nothing_fits() {
    let mut draft = draft(board(), &LOADS);
    let why = take(&mut draft, "add_supply_areas", json!({ "clearance_mm": 5 })).unwrap_err();
    assert_eq!(why, "No room for an area of +5V, +3V3.");
    // Only J1 is left on SDA, so there is nothing to join.
    let mut alone = board();
    Arc::make_mut(&mut Arc::make_mut(&mut alone.footprints)[3]).pads[2].net = NetId::NONE;
    let mut draft = self::draft(alone, &LOADS);
    let done = take(&mut draft, "add_supply_areas", json!({ "nets": ["+5V", "SDA"] })).unwrap();
    assert_eq!(done.said, "Added areas of +5V on L0. No room for an area of SDA.");
}

#[test]
fn without_loads_the_named_supplies_count() {
    let mut draft = draft(board(), &[]);
    take(&mut draft, "add_supply_areas", json!({})).unwrap();
    let mut nets: Vec<String> = areas(&draft).into_iter().map(|(net, _)| net).collect();
    nets.sort();
    assert_eq!(nets, ["+3V3", "+5V"]);
}

#[test]
fn a_power_layer_is_for_nets_that_go_far() {
    let mut board = board();
    Arc::make_mut(&mut board.layers)[2].kind = LayerKind::Copper(CopperUse::Power);
    let mut draft = draft(board, &LOADS);
    take(&mut draft, "add_supply_areas", json!({})).unwrap();
    // U1 is 4 mm from J1. U3 is 12 mm from U1, and 4 mm lower.
    assert_eq!(areas(&draft), [pair("+5V", 0), pair("+3V3", 0)]);
    draft.undo().unwrap();
    let mut far = draft.board().clone();
    let part = Arc::make_mut(&mut Arc::make_mut(&mut far.footprints)[1]);
    part.place.at.x = mm(-9.);
    let mut draft = Draft::new(of(far)).unwrap();
    take(&mut draft, "add_supply_areas", json!({})).unwrap();
    let mut found = areas(&draft);
    found.sort();
    assert_eq!(found, [pair("+3V3", 2), pair("+5V", 0)]);
}

/// U3 is a module whose antenna reaches up past its pads.
#[test]
fn a_whole_power_layer_stays_off_the_antenna_of_a_module() {
    let mut board = board();
    let fab = board.layers.len() as u8;
    let layers = Arc::make_mut(&mut board.layers);
    layers[2].kind = LayerKind::Copper(CopperUse::Power);
    layers.push(Layer {
        name: "F.Fab".into(),
        title: None,
        kind: LayerKind::Fab,
        side: Side::Top,
    });
    let parts = Arc::make_mut(&mut board.footprints);
    Arc::make_mut(&mut parts[1]).place.at.x = mm(-9.);
    let module = Arc::make_mut(&mut parts[3]);
    module.library = "RF_Module:ESP32-WROOM-32".into();
    let corners = [(-1., -9.), (1., -9.), (1., 5.), (-1., 5.), (-1., -9.)];
    let line = |ends: &[sketch::At]| sketch::line(fab, 0, ends[0], ends[1]);
    module.shapes = corners.windows(2).map(line).collect();
    let mut draft = draft(board, &LOADS);
    take(&mut draft, "add_supply_areas", json!({})).unwrap();
    let zones = &draft.board().zones;
    let plane = zones.iter().find(|zone| zone.layers.contains(LayerId(2))).unwrap();
    let space = ecad_connect::antenna_space(draft.board(), 3, 15 * MM).unwrap();
    let space = Rect::around(space.concat());
    let inside = |p: &Point| p.x > space.min.x && p.x < space.max.x && p.y > space.min.y && p.y < space.max.y;
    assert!(!plane.outline.concat().iter().any(inside), "{:?}", plane.outline);
    let left = Rect::around(plane.outline.concat());
    assert!(
        left.max.x > mm(9.) && left.max.y > mm(9.),
        "the rest of the board has it"
    );
}

#[test]
fn routing_a_whole_board_can_add_them_first() {
    let mut draft = draft(board(), &LOADS);
    let done = take(&mut draft, "route_nets", json!({ "supply_areas": true })).unwrap();
    assert!(
        done.said.starts_with("Added areas of +5V on L0, +3V3 on L0. Routed "),
        "{}",
        done.said
    );
    assert_eq!((areas(&draft).len(), Size::of(draft.board()).open), (2, 0));
    draft.undo().unwrap();
    assert_eq!(
        (areas(&draft).len(), draft.board().tracks.len()),
        (0, 0),
        "all of it is one step"
    );
    // Without a layer for power they are only added if asked for.
    take(&mut draft, "route_nets", json!({ "path_areas": false })).unwrap();
    assert_eq!(areas(&draft), []);
    let mut layered = board();
    Arc::make_mut(&mut layered.layers)[2].kind = LayerKind::Copper(CopperUse::Power);
    let mut draft = self::draft(layered, &LOADS);
    take(&mut draft, "route_nets", json!({})).unwrap();
    assert_eq!(areas(&draft).len(), 2);
}

/// A chip with three capacitors on the left, another on the right, and a resistor by itself in the middle.
#[test]
fn pads_of_a_supply_that_lie_together_get_a_small_area() {
    let mut board = board();
    let under = |name: &str, x: f64| part(name, (x, 1.), &[(2, "power_in"), (3, "power_in")]);
    let over = |name: &str, x: f64| part(name, (x, -3.), &[(3, "power_in"), (2, "power_in")]);
    board.footprints = Arc::new(vec![
        under("U1", -8.5),
        under("C1", -6.5),
        over("C2", -8.5),
        over("C3", -6.5),
        under("R1", 0.),
        under("U2", 8.5),
        under("C4", 6.5),
        over("C5", 8.5),
        over("C6", 6.5),
    ]);
    let mut draft = draft(board, &[]);
    let done = take(&mut draft, "route_nets", json!({ "path_areas": true })).unwrap();
    assert!(done.said.contains("Added 2 small areas at chips"), "{}", done.said);
    let zones = &draft.board().zones;
    assert_eq!(areas(&draft), [pair("+3V3", 0), pair("+3V3", 0)]);
    let around = |zone: &Arc<Zone>| Rect::around(zone.outline.concat());
    let found: Vec<Rect> = zones.iter().map(around).collect();
    assert!(found.iter().all(|area| area.max.x.min(-area.min.x) < 0), "{found:?}");
    assert_eq!(Size::of(draft.board()).open, 0);
}

#[test]
fn supplies_get_wider_tracks_than_signals_where_nobody_chose_a_width() {
    let mut chosen = board();
    let class = NetClass {
        name: "Chosen".into(),
        track_width: Some(mm(0.3)),
        ..NetClass::default()
    };
    Arc::make_mut(&mut chosen.classes).push(class);
    Arc::make_mut(&mut chosen.nets)[2].class = 1;
    let mut draft = draft(chosen, &[]);
    // The narrowest and the widest track of +5V, +3V3 and SDA.
    let mut widths = |given: Value| {
        take(&mut draft, "route_nets", given).unwrap();
        let of = |net: u32| {
            let tracks = draft.board().tracks.iter().filter(|track| track.net == NetId(net));
            let widths = || tracks.clone().map(|track| track.width);
            (widths().min().unwrap(), widths().max().unwrap())
        };
        let found = [1, 2, 4].map(of);
        assert_eq!(draft.board().classes.len(), 2, "it is for this once only");
        assert!(draft.board().net_routing.is_empty());
        draft.undo().unwrap();
        found
    };
    let usual = [0.5, 0.3, 0.2].map(|width| (mm(width), mm(width)));
    assert_eq!(widths(json!({ "path_areas": false })), usual);
    assert_eq!(
        widths(json!({ "supply_mm": 0.8, "path_areas": false }))[0],
        (mm(0.8), mm(0.8))
    );
    assert_eq!(
        widths(json!({ "supply_mm": 0, "path_areas": false }))[0],
        (mm(0.2), mm(0.2))
    );
}

/// Between the walls there is room for 0.4 mm, and the least of the board is 0.35 mm, more than its class has.
#[test]
fn a_supply_without_room_is_no_narrower_than_the_board_allows() {
    let mut board = board();
    Arc::make_mut(&mut board.limits).track_width = Some(mm(0.35));
    let wall = |y: f64| (-3..4).map(move |x| part("R1", (f64::from(x), y), &[(0, "passive")]));
    let ends = [
        part("J1", (-8.5, 0.), &[(1, "passive")]),
        part("U1", (8.5, 0.), &[(1, "power_in")]),
    ];
    board.footprints = Arc::new(ends.into_iter().chain(wall(-0.9)).chain(wall(0.9)).collect());
    let mut draft = draft(board, &[]);
    take(&mut draft, "route_nets", json!({})).unwrap();
    let widths = draft.board().tracks.iter().map(|track| track.width);
    assert!(
        widths.clone().min() >= Some(mm(0.35)),
        "{:?}",
        widths.collect::<Vec<_>>()
    );
}

/// J1 feeds the fuse F1, and that the regulator U1, which makes +3V3.
#[test]
fn the_way_of_the_whole_current_gets_areas_when_a_board_is_routed() {
    let mut board = board();
    let parts = Arc::make_mut(&mut board.footprints);
    parts[0] = part("J1", (-8., 0.), &[(5, "passive"), (3, "passive"), (4, "passive")]);
    parts.push(part("F1", (-6., 4.), &[(5, "passive"), (1, "passive")]));
    Arc::make_mut(&mut board.nets).push(Net {
        name: "Net-(F1-Pad1)".into(),
        class: 0,
    });
    let mut draft = draft(board, &[]);
    take(&mut draft, "route_nets", json!({})).unwrap();
    let mut found = areas(&draft);
    found.sort();
    assert_eq!(found, [pair("+3V3", 0), pair("+5V", 0), pair("Net-(F1-Pad1)", 0)]);
    let is_cut = |zone: &Arc<Zone>| matches!(zone.pour.corners, Corners::Chamfer(_));
    assert!(draft.board().zones.iter().all(is_cut));
    assert_eq!(Size::of(draft.board()).open, 0);
    draft.undo().unwrap();
    take(&mut draft, "route_nets", json!({ "path_areas": false })).unwrap();
    assert_eq!(areas(&draft), []);
}

#[test]
fn on_two_layers_the_way_gets_areas_only_for_a_large_current() {
    let two = |mut board: Board| {
        let layers = Arc::make_mut(&mut board.layers);
        layers[2..4].iter_mut().for_each(|layer| layer.kind = LayerKind::User);
        board
    };
    assert!(path_wants_areas(&board()));
    assert!(!path_wants_areas(&two(board())));
    let loaded = |amps: f64| draft(two(board()), &[("U1", "+5V", amps), ("U2", "+3V3", 1.)]);
    assert!(!path_wants_areas(loaded(1.2).board()));
    assert!(path_wants_areas(loaded(2.).board()));
}
