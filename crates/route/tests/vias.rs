//! Placing a via alone, and what size vias have.

mod common;

use std::sync::Arc;

use common::sketch::{at, pad, track, via, zone};
use common::*;
use ecad_model::*;
use ecad_route::*;
use ecad_rules::shape::Strokes;
use ecad_rules::{ItemId, Rules};

fn options(mode: Mode) -> ViaOptions {
    ViaOptions {
        net: None,
        kind: ViaKind::Through,
        span: (TOP, BOTTOM),
        size: None,
        mode,
        reach: 0,
    }
}

#[test]
fn a_via_takes_the_net_and_the_middle_of_what_is_under_it() {
    let board = with_tracks(vec![track(1, 0, (0.0, 0.0), (10.0, 0.0))]);
    let placed = place_via(&world(&board), at((5.0, 0.05)), &options(Mode::WalkAround)).unwrap();
    assert_eq!((placed.via.at, placed.via.net), (at((5.0, 0.0)), NetId(1)));
    assert_eq!(placed.on, Some(ItemId::Track(0)));
    let new = placed.command().on(&board).unwrap().board;
    assert_eq!((new.vias.len(), new.vias[0].at), (1, at((5.0, 0.0))));
}

#[test]
fn a_via_in_an_area_takes_its_net_and_one_on_nothing_needs_a_net() {
    let mut board = board();
    board.zones = vec![Arc::new(zone(3, 1, &[((0.0, 0.0), (9.0, 9.0))]))].into();
    let place = |to, options| place_via(&world(&board), at(to), &options);
    assert_eq!(place((4.0, 4.0), options(Mode::Stop)).unwrap().via.net, NetId(3));
    assert_eq!(place((20.0, 4.0), options(Mode::Stop)), Err(NoVia::NoNet));
    let chosen = ViaOptions {
        net: Some(NetId(2)),
        ..options(Mode::Stop)
    };
    assert_eq!(place((20.0, 4.0), chosen).unwrap().via.net, NetId(2));
}

#[test]
fn a_via_too_close_to_something_is_moved_refused_or_marked() {
    let board = with_pads(vec![pad(1, (0.0, 0.0))]);
    let place = |mode| {
        let options = ViaOptions {
            net: Some(NetId(2)),
            ..options(mode)
        };
        place_via(&world(&board), at((0.9, 0.0)), &options)
    };
    // Half the pad, the clearance and half the via.
    assert_eq!(place(Mode::WalkAround).unwrap().via.at, at((1.0, 0.0)));
    let Err(NoVia::NoRoom(Some(clash))) = place(Mode::Stop) else {
        panic!()
    };
    assert_eq!((clash.found, clash.wanted), (mm(0.1), mm(0.2)));
    let marked = place(Mode::Mark).unwrap();
    assert_eq!((marked.via.at, marked.clashes), (at((0.9, 0.0)), vec![clash]));
}

/// Rings that just overlap are joined by a neck that is thinner than any track.
#[test]
fn a_via_does_not_half_overlap_another_of_its_net() {
    let mut board = board();
    board.vias = vec![via(1, (0, 3), (0.0, 0.0))].into();
    let options = ViaOptions {
        net: Some(NetId(1)),
        ..options(Mode::WalkAround)
    };
    let placed = place_via(&world(&board), at((0.56, 0.0)), &options).unwrap();
    let apart = placed.via.at.distance(at((0.0, 0.0))) - mm(0.6) as f64;
    assert!((9_990.0..10_010.0).contains(&apart), "{apart} between the rings");
    let marked = ViaOptions {
        mode: Mode::Mark,
        ..options
    };
    let placed = place_via(&world(&board), at((0.56, 0.0)), &marked).unwrap();
    assert_eq!(placed.clashes, []);
}

/// A rule for one area asks for smaller vias there than elsewhere.
#[test]
fn a_via_has_the_size_that_is_asked_for_where_it_ends_up() {
    let mut area = zone(0, 0, &[]);
    area.name = Some("small".into());
    area.outline = vec![[(-3.0, -3.0), (3.0, -3.0), (3.0, 3.0), (-3.0, 3.0)].map(at).to_vec()];
    area.keepout = Some(Keepout::default());
    let mut board = board();
    board.zones = vec![Arc::new(area)].into();
    let rule = "(version 1)\n(rule small (constraint via_diameter (max 0.5mm))
        (condition \"A.intersectsArea('small')\"))";
    let settings = DesignSettings {
        custom_rules: Some(rule.into()),
        ..DesignSettings::default()
    };
    let none = |_: &Board, _: &Text, _: Option<&Footprint>| Strokes::default();
    let world = Arc::new(World::new(Arc::new(Rules::new(&board, &settings, none))));
    let mut route = Route::start(world, at((0.0, 0.0)), Options::on(TOP)).unwrap();
    route.change_layer(BOTTOM, Through::All);
    let mut size_at = |x| route.move_to(at((x, 0.0))).head.vias[0].size;
    assert_eq!((size_at(2.0), size_at(8.0), size_at(1.0)), (mm(0.5), mm(0.6), mm(0.5)));
    route.move_to(at((8.0, 0.0)));
    route.fix();
    assert_eq!(route.preview().fixed.vias[0].size, mm(0.6));
}

#[test]
fn a_via_goes_in_a_pad_only_where_the_board_allows_it() {
    let mut board = with_pads(vec![pad(1, (0.0, 0.0))]);
    let place = |board: &Board, mode| {
        let options = ViaOptions {
            net: Some(NetId(1)),
            ..options(mode)
        };
        place_via(&world(board), at((0.1, 0.0)), &options)
    };
    assert_eq!(place(&board, Mode::Stop).unwrap().via.at, at((0.0, 0.0)));
    Arc::make_mut(&mut board.via_rules).in_pad = ViaInPad::FilledAndCapped;
    let Err(NoVia::NoRoom(Some(clash))) = place(&board, Mode::Stop) else {
        panic!("a via that is not filled and capped went in the pad")
    };
    assert_eq!(clash.kind, ClashKind::InPad);
    assert!(NoVia::NoRoom(Some(clash)).to_string().contains("pad"));
    // Half the pad and half the hole, so the hole just touches the pad.
    let moved = place(&board, Mode::WalkAround).unwrap().via.at.distance(at((0.0, 0.0)));
    assert!(
        (649_990.0..650_010.0).contains(&moved),
        "{moved} from the middle of the pad"
    );
    let through = &mut Arc::make_mut(&mut board.via_rules).kinds[ViaKind::Through as usize].cover;
    (through.filled, through.capped) = (Some(true), Some(true));
    let placed = place(&board, Mode::Stop).unwrap();
    assert_eq!((placed.via.at, placed.via.cover.filled), (at((0.0, 0.0)), Some(true)));
}

#[test]
fn the_ring_and_the_hole_of_a_via_hold_each_other_in() {
    let mut board = board();
    board.limits = Arc::new(Limits {
        via_size: Some(mm(0.4)),
        hole: Some(mm(0.2)),
        annular_ring: Some(mm(0.1)),
        ..Default::default()
    });
    let rules = |board: &Board| Rules::new(board, &DesignSettings::default(), |_, _, _| Strokes::default());
    let standing = via(1, (0, 1), (0.0, 0.0));
    let [size, hole] = Widths::of_via(&rules(&board), &standing);
    assert_eq!(size.least, standing.drill + mm(0.2));
    assert_eq!((hole.least, hole.most), (mm(0.2), Some(standing.size - mm(0.2))));
    assert!(size.allow(standing.size) && hole.allow(standing.drill));
    // Without a ring to keep to, the board's own least counts.
    Arc::make_mut(&mut board.limits).annular_ring = Some(0);
    let mut thin = standing.clone();
    thin.drill = mm(0.2);
    assert_eq!(Widths::of_via(&rules(&board), &thin)[0].least, mm(0.4));
}
