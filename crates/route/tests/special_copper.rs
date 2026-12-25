//! Pads and vias that are not the same on all layers, vias that keep their net, parts that join nets or pads, and texts
//! with variables.

mod common;

#[path = "../../check/tests/boards/mod.rs"]
mod boards;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use common::sketch::{At, at, line, on, pad, part, track, via, zone};
use common::*;
use ecad_check::drc::{Checked, Kind, Progress};
use ecad_connect::Connectivity;
use ecad_model::*;
use ecad_route::*;
use ecad_rules::Rules;
use ecad_rules::shape::Strokes;

const ALL: [u8; 4] = [0, 1, 2, 3];

/// How far a track of no net, or of that of the pad it starts on, gets to the right on a layer before it has to stop,
/// in millimetres.
fn gets_to(board: &Board, from: At, layer: u8) -> f64 {
    let options = Options {
        mode: Mode::Stop,
        ..Options::on(LayerId(layer))
    };
    let mut route = start_with(board, from, options);
    assert_eq!(route.layer(), LayerId(layer));
    to_mm(route.move_to(at((from.0 + 10.0, from.1))).end.x)
}

fn is_near(found: f64, wanted: f64) {
    assert!((found - wanted).abs() < 1e-5, "{found} and not {wanted}");
}

fn with_via(via: Via) -> Board {
    Board {
        vias: vec![via].into(),
        ..board()
    }
}

fn back_drilled(net: u32, place: At) -> Via {
    let drill = BackDrill {
        width: mm(1.0),
        span: (BOTTOM, LayerId(2)),
    };
    let machining = Machining {
        back_drills: [None, Some(drill)],
        ..Machining::default()
    };
    Via {
        machining: Some(machining.into()),
        ..via(net, (0, 3), place)
    }
}

/// What the design rule check says of the board but that something is not joined yet.
fn findings(board: &Board) -> Vec<Kind> {
    let none = |_: &Board, _: &Text, _: Option<&Footprint>| Strokes::default();
    let rules = Rules::new(board, &DesignSettings::default(), none);
    let checked = Checked::new(rules, &Progress::default()).unwrap();
    let kinds = checked.findings().into_iter().map(|finding| finding.kind);
    let is_told = |kind: &Kind| matches!(kind, Kind::Clearance | Kind::Short | Kind::PostMachinedLayer);
    kinds.filter(is_told).collect()
}

#[test]
fn a_via_is_passed_by_the_width_it_has_on_the_layer() {
    let mut other = via(1, (0, 3), (5.0, 0.0));
    other.pads = on(&[0, 3]);
    other.others = vec![(on(&[3]), mm(1.6))];
    let board = with_via(other);
    // Half the ring, the clearance and half the track.
    is_near(gets_to(&board, (0.0, 0.0), 0), 5.0 - 0.3 - 0.3);
    is_near(gets_to(&board, (0.0, 0.0), 3), 5.0 - 0.8 - 0.3);
    // Without a ring there is still the hole, from which copper stays 0.25 mm away.
    is_near(gets_to(&board, (0.0, 0.0), 1), 5.0 - 0.15 - 0.25 - 0.1);
}

#[test]
fn a_pad_is_passed_and_ended_on_as_it_is_on_the_layer() {
    let look = PadLook {
        layers: on(&[3]),
        shape: PadShape::Rect,
        size: (mm(2.0), mm(1.0)),
        offset: at((-0.8, 0.0)),
    };
    let special = Pad {
        kind: PadKind::Through,
        drill: Some((mm(0.3), mm(0.3))),
        layers: on(&ALL),
        others: vec![look],
        ..pad(1, (5.0, 0.0))
    };
    let board = with_pads(vec![special]);
    is_near(gets_to(&board, (0.0, 0.0), 0), 5.0 - 0.5 - 0.3);
    is_near(gets_to(&board, (0.0, 0.0), 3), 5.0 - 1.8 - 0.3);
    let middle = |layer| start_with(&board, (5.0, 0.0), Options::on(layer)).preview().end;
    assert_eq!((middle(TOP), middle(BOTTOM)), (at((5.0, 0.0)), at((4.2, 0.0))));
}

#[test]
fn nothing_leads_to_a_ring_that_is_drilled_out_again() {
    let mut board = with_via(back_drilled(1, (5.0, 0.0)));
    // A route from there takes a layer where the ring is left.
    let layer = |from| start_with(&board, (5.0, 0.0), Options::on(from)).layer();
    assert_eq!((layer(TOP), layer(BOTTOM)), (TOP, TOP));
    // To another net it is as wide as the drill was.
    is_near(gets_to(&board, (0.0, 0.0), 0), 5.0 - 0.3 - 0.3);
    is_near(gets_to(&board, (0.0, 0.0), 3), 5.0 - 0.5 - 0.3);
    // A track of its own net joins it on the top, and may not touch it below.
    board.tracks = vec![track(1, 0, (0.0, 0.0), (0.0, 1.0)), track(1, 3, (0.0, 0.0), (0.0, 1.0))].into();
    is_near(gets_to(&board, (0.0, 0.0), 0), 10.0);
    is_near(gets_to(&board, (0.0, 0.0), 3), 5.0 - 0.5 - 0.1);
}

#[test]
fn a_dragged_via_stays_what_it_is() {
    let mut special = back_drilled(1, (0.0, 0.0));
    special.others = vec![(on(&[1]), mm(0.9))];
    special.free = true;
    let mut board = with_via(special.clone());
    board.tracks = vec![
        track(1, 3, (3.0, -2.0), (3.0, 2.0)),
        track(2, 1, (-3.0, -2.0), (-3.0, 2.0)),
    ]
    .into();
    let options = DragOptions {
        layer: TOP,
        mode: Mode::Stop,
        reach: 0,
    };
    let mut drag = Drag::start(world(&board), at((0.0, 0.0)), options).unwrap();
    let via = drag.move_to(at((0.0, 1.0))).laid.vias.remove(0);
    let moved = Via {
        at: at((0.0, 1.0)),
        ..special
    };
    assert_eq!(via, moved);
    // Below, its drill would cut into the track of its own net.
    let x = to_mm(drag.move_to(at((3.0, 1.0))).laid.vias[0].at.x);
    assert!((2.398..2.4).contains(&x), "{x}");
    // On the second layer it is wider than elsewhere.
    let x = to_mm(drag.move_to(at((-3.0, 1.0))).laid.vias[0].at.x);
    assert!((-2.25..-2.248).contains(&x), "{x}");
}

#[test]
fn a_via_keeps_its_net_unless_it_is_on_copper_that_gives_it_one() {
    let mut board = with_tracks(vec![track(1, 0, (0.0, 0.0), (9.0, 0.0))]);
    board.zones = vec![Arc::new(zone(1, 1, &[((0.0, 3.0), (9.0, 9.0))]))].into();
    let is_free = |place| {
        let options = ViaOptions {
            net: Some(NetId(1)),
            kind: ViaKind::Through,
            span: (TOP, BOTTOM),
            size: None,
            mode: Mode::Stop,
            reach: 0,
        };
        place_via(&world(&board), at(place), &options).unwrap().via.free
    };
    let places = [(5.0, 0.0), (5.0, 6.0), (20.0, 0.0)];
    assert_eq!(places.map(is_free), [false, true, true]);
}

#[test]
fn an_old_way_through_a_via_that_keeps_its_net_stays() {
    let replaced = |free| {
        let mut board = with_pads(vec![pad(1, (0.0, 0.0)), pad(1, (10.0, 0.0))]);
        let ends = [(2.0, 3.0), (8.0, 3.0)];
        board.vias = ends
            .map(|place| Via {
                free,
                ..via(1, (0, 3), place)
            })
            .to_vec()
            .into();
        board.tracks = vec![
            track(1, 0, (0.0, 0.0), ends[0]),
            track(1, 3, ends[0], ends[1]),
            track(1, 0, ends[1], (10.0, 0.0)),
        ]
        .into();
        let mut route = start(&board, (0.0, 0.0));
        route.move_to(at((10.0, 0.0)));
        assert_eq!(route.fix(), Fixed::Arrived);
        let after = route.command().unwrap().on(&board).unwrap().board;
        (after.vias.len(), after.tracks.len())
    };
    assert_eq!((replaced(false), replaced(true)), ((0, 1), (2, 4)));
}

/// Two pads beside each other in one part, with a bar of copper between them.
fn pair(nets: [u32; 2], join: impl FnOnce(&mut Footprint)) -> Footprint {
    let pads = [("1", nets[0], 5.0), ("2", nets[1], 7.0)].map(|(number, net, x)| Pad {
        number: number.into(),
        ..pad(net, (x, 0.0))
    });
    let mut part = part((0.0, 0.0), pads.to_vec());
    join(&mut part);
    part
}

#[test]
fn a_net_tie_is_led_to_at_the_pad_of_the_net() {
    let mut board = board();
    let tie = pair([1, 2], |part| {
        part.net_ties = vec![vec!["1".into(), "2".into()]];
        part.shapes = vec![line(0, 0, (5.0, 0.0), (7.0, 0.0))];
    });
    let far = [(1, 0.0), (2, 12.0)].map(|(net, x)| Arc::new(part((0.0, 0.0), vec![pad(net, (x, 0.0))])));
    board.footprints = far.into_iter().chain([Arc::new(tie)]).collect::<Vec<_>>().into();
    for (from, to) in [(0.0, 5.0), (12.0, 7.0)] {
        let mut route = start(&board, (from, 0.0));
        route.move_to(at((to, 0.0)));
        assert_eq!(route.fix(), Fixed::Arrived);
        board = route.command().unwrap().on(&board).unwrap().board;
    }
    assert_eq!((board.tracks.len(), findings(&board)), (2, vec![]));
    assert_eq!(Connectivity::new(&board).lines().count(), 0);
}

#[test]
fn what_a_part_joins_inside_needs_no_track() {
    let both_ways: [fn(&mut Footprint); 2] = [
        |part| part.joined_pads = vec![vec!["1".into(), "2".into()]],
        |part| {
            part.pads[1].number = "1".into();
            part.same_numbers_join = true;
        },
    ];
    for join in both_ways {
        let mut board = with_pads(vec![pad(1, (-20.0, 0.0))]);
        Arc::make_mut(&mut board.footprints).push(Arc::new(pair([1, 1], join)));
        let joined = Connectivity::new(&board);
        assert_eq!(joined.missing_on(NetId(1)), 1);
        // The other pad of the part is much nearer.
        let mut route = start(&board, (7.0, 0.0));
        route.finish(&joined, &Arc::new(AtomicBool::new(false))).unwrap();
        assert_eq!(route.preview().end, at((-20.0, 0.0)));
        let after = route.command().unwrap().on(&board).unwrap().board;
        assert_eq!(Connectivity::new(&after).missing_on(NetId(1)), 0);
    }
}

#[test]
fn a_text_is_as_long_as_its_variables_make_it() {
    let stops = |words: &str| {
        let mut board = with_pads(vec![pad(1, (-20.0, 0.0))]);
        board.variables = Arc::new([("WORD".into(), "MUCH LONGER".into())].into());
        let style = TextStyle {
            size: (mm(1.0), mm(1.0)),
            thickness: None,
            bold: false,
            italic: false,
            mirrored: false,
            h: HAlign::Centre,
            v: VAlign::Middle,
            face: None,
        };
        let text = Text {
            text: words.into(),
            at: at((9.0, 0.0)),
            angle: 0.0,
            style,
            room: None,
            layer: TOP,
            knockout: false,
            outlines: None,
            visible: true,
            src: None,
        };
        board.texts = vec![text].into();
        let rules = Rules::new(&board, &DesignSettings::default(), boards::draw);
        let options = Options {
            mode: Mode::Stop,
            ..Options::on(TOP)
        };
        let mut route = Route::start(Arc::new(World::new(Arc::new(rules))), at((-20.0, 0.0)), options).unwrap();
        route.move_to(at((20.0, 0.0))).end.x
    };
    assert_eq!(stops("${WORD}"), stops("MUCH LONGER"));
    assert!(stops("${WORD}") + mm(1.0) < stops("X"));
}
