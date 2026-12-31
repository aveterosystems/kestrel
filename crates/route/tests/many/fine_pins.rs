//! A track of 1 mm that has to reach the middle one of five pins at 0.65 mm, with another part close in front of them.

use std::sync::Arc;

use ecad_model::*;
use ecad_route::Neck;
use ecad_rules::ItemId;

use crate::common::sketch::{self, At};
use crate::common::{self, TOP};
use crate::{after, faults, few, routed};

/// The middle one of the pins, on the wide net.
const PIN: ItemId = ItemId::Pad(0, 2);
const POWER: NetId = NetId(1);

/// Its pads have numbers of their own, as those with the same are one.
fn part(mut pads: Vec<Pad>) -> Arc<Footprint> {
    let numbers = pads.iter_mut().zip(1..);
    numbers.for_each(|(pad, n)| pad.number = n.to_string().into());
    Arc::new(sketch::part((0.0, 0.0), pads))
}

/// The pins of the first part are on the nets 2, 3, 1, 4 and 5. The wide net keeps `clearance` from all others.
fn board(clearance: f64) -> Board {
    let mut board = common::with_edge();
    let sized = |net, place, size: At| Pad {
        shape: PadShape::Rect,
        size: (mm(size.0), mm(size.1)),
        ..sketch::pad(net, place)
    };
    let pins = [2, 3, 1, 4, 5].into_iter().zip(-2..);
    let pins = pins.map(|(net, n)| sized(net, (1.0, 0.65 * f64::from(n)), (1.575, 0.4)));
    let opposite = (-2..=2).map(|n| sized(0, (-1.8875, 1.27 * f64::from(n)), (2.05, 0.6)));
    let heat = sized(0, (3.1625, 0.0), (2.0, 3.0));
    let far = [
        (1, (-3.8, -3.8)),
        (2, (0.0, -3.8)),
        (3, (3.8, -3.8)),
        (4, (0.0, 3.8)),
        (5, (3.8, 3.8)),
    ];
    let far = far.map(|(net, place)| sketch::pad(net, place));
    let parts = [pins.collect(), opposite.chain([heat]).collect(), far.to_vec()];
    board.footprints = Arc::new(parts.map(part).to_vec());
    let power = NetClass {
        name: "Power".into(),
        clearance: Some(mm(clearance)),
        track_width: Some(mm(1.0)),
        via_size: Some(mm(0.8)),
        via_drill: Some(mm(0.4)),
        ..NetClass::default()
    };
    Arc::make_mut(&mut board.classes).push(power);
    Arc::make_mut(&mut board.nets)[POWER.0 as usize].class = 1;
    board
}

#[test]
fn a_wide_track_reaches_a_fine_pin_and_says_where_it_is_narrow() {
    let board = board(0.25);
    let many = routed(&board, &few());
    assert_eq!((many.wanted, many.open.len()), (5, 0));
    assert_eq!(faults(&after(&board, &many)), []);
    let of_power = |neck: &&Neck| neck.net == POWER;
    let necks: Vec<&Neck> = many.necks.iter().filter(of_power).collect();
    let track = necks.iter().find(|neck| neck.length.is_some()).unwrap();
    assert_eq!((track.pad, track.usual), (PIN, mm(1.0)));
    assert!(track.length < Some(mm(2.5)), "{track:?}");
    // The usual via has no room between the two parts.
    let via = necks.iter().find(|neck| neck.length.is_none()).unwrap();
    assert_eq!((via.pad, via.width, via.usual), (PIN, mm(0.6), mm(0.8)));
}

#[test]
fn a_narrow_part_is_as_wide_as_there_is_room_for() {
    let mut board = board(0.25);
    // Without the part in front of the pins the usual via has room, and only the pins hold the track in.
    Arc::make_mut(&mut board.footprints).remove(1);
    let many = routed(&board, &few());
    assert_eq!(many.open, []);
    assert_eq!(faults(&after(&board, &many)), []);
    let necks: Vec<_> = many.necks.iter().filter(|neck| neck.net == POWER).collect();
    let [neck] = necks[..] else { panic!("{necks:?}") };
    // 0.25 mm from both neighbours leaves 0.4 mm.
    assert_eq!((neck.pad, neck.width), (PIN, mm(0.4)));
}

/// The project gives no least width, and the neighbours leave less than 0.1 mm.
#[test]
fn a_track_that_nobody_can_make_joins_nothing() {
    let mut board = board(0.41);
    Arc::make_mut(&mut board.limits).track_width = Some(0);
    let many = routed(&board, &few());
    assert!(many.laid.tracks.iter().all(|track| track.width >= mm(0.1)));
    assert!(many.open.iter().any(|open| open.net == POWER));
}

/// The only way is a gap of 0.9 mm, 6 mm long, which is more than a neck of 0.3 mm may be by its heat.
#[test]
fn a_net_that_may_be_narrow_anywhere_goes_on_wide_past_a_long_gap() {
    let mut board = board(0.2);
    let sized = |net, place, size: At| Pad {
        shape: PadShape::Rect,
        size: (mm(size.0), mm(size.1)),
        layers: board.copper().collect(),
        ..sketch::pad(net, place)
    };
    let ends = [(-3.9, -2.0), (3.9, 2.0)].map(|place| sketch::pad(POWER.0, place));
    let beside = [-2.4, 2.4].map(|y| sized(0, (0.0, y), (6.0, 3.9)));
    board.footprints = Arc::new(vec![part([ends, beside].concat())]);
    let name = board.nets[POWER.0 as usize].name.clone();
    let neck = NeckDown {
        width: mm(0.3),
        longest: Nm::MAX,
    };
    let routing = Arc::make_mut(&mut board.net_routing).entry(name).or_default();
    routing.neck = Some(neck);
    let many = routed(&board, &few());
    assert_eq!((many.open.len(), &many.necks[..]), (0, &[][..]));
    assert_eq!(faults(&after(&board, &many)), []);
    let widths = || many.laid.tracks.iter().map(|track| track.width);
    assert!(widths().min() <= Some(mm(0.5)));
    assert_eq!(widths().max(), Some(mm(1.0)));
}

/// Every other pin is on the wide net, with a far pad to feed them.
fn row_of_power_pins() -> Board {
    let mut board = board(0.2);
    let nets = [1, 2, 1, 3, 1, 4, 1, 5, 1].into_iter().zip(-4..);
    let pin = |(net, n)| Pad {
        shape: PadShape::Rect,
        size: (mm(1.575), mm(0.4)),
        ..sketch::pad(net, (1.0, 0.65 * f64::from(n)))
    };
    let parts = Arc::make_mut(&mut board.footprints);
    parts.remove(1);
    parts[0] = part(nets.map(pin).collect());
    board
}

#[test]
fn necks_from_pin_to_pin_are_no_longer_in_all_than_their_heat_allows() {
    let board = row_of_power_pins();
    let many = routed(&board, &few());
    assert_eq!(many.open, []);
    assert_eq!(faults(&after(&board, &many)), []);
    let necks: Vec<_> = many.necks.iter().filter(|neck| neck.length.is_some()).collect();
    assert!(!necks.is_empty());
    assert!(necks.iter().all(|neck| !neck.is_too_long()), "{necks:?}");
}

#[test]
fn a_pad_that_nothing_can_leave_is_told_with_what_shuts_it_in() {
    let board = board(0.4);
    let many = routed(&board, &few());
    assert_eq!((many.wanted, many.open.len()), (5, 1));
    let shut_in = many.open[0].shut_in.as_ref().unwrap();
    assert_eq!(shut_in.pad, PIN);
    assert_eq!(shut_in.by[..2], [ItemId::Pad(0, 1), ItemId::Pad(0, 3)]);
    assert_eq!((shut_in.width, shut_in.clearance), (mm(0.2), mm(0.4)));
    // The others are laid as if it weren't there, at once. The pin is too close to its neighbours itself.
    assert_eq!(faults(&after(&board, &many)), faults(&board));
    assert!(many.work < 2_000_000, "{}", many.work);
}

#[test]
fn pins_with_no_room_to_spare_are_reached_beside_many_pads_off_their_grid() {
    let mut board = common::with_edge();
    // A track of 0.2 mm has exactly 0.2 mm to both sides when it leaves a pin along its middle.
    let pins = (0..5).map(|n| Pad {
        shape: PadShape::Rect,
        size: (mm(0.8), mm(0.2)),
        ..sketch::pad(n + 1, (0.0, 0.4 * f64::from(n) - 0.8))
    });
    let far = (0..10).map(|n| {
        sketch::pad(
            n % 5 + 1,
            (if n < 5 { -3.625 } else { 3.625 }, 1.4 * f64::from(n % 5) - 2.775),
        )
    });
    board.footprints = Arc::new(vec![part(pins.collect()), part(far.collect())]);
    let many = routed(&board, &few());
    assert_eq!(many.open, []);
    assert_eq!(faults(&after(&board, &many)), []);
}

#[test]
fn pads_that_are_shut_in_together_do_not_keep_the_rest_of_their_net_open() {
    let mut board = common::with_edge();
    let wall = |place, size: At| Pad {
        shape: PadShape::Rect,
        size: (mm(size.0), mm(size.1)),
        ..sketch::pad(0, place)
    };
    // The first two pads of the net can only be joined to each other.
    let pads = vec![
        sketch::pad(1, (-0.8, 0.0)),
        sketch::pad(1, (0.8, 0.0)),
        wall((0.0, -1.5), (4.4, 0.4)),
        wall((0.0, 1.5), (4.4, 0.4)),
        wall((-2.0, 0.0), (0.4, 3.4)),
        wall((2.0, 0.0), (0.4, 3.4)),
        sketch::pad(1, (3.8, -3.8)),
        sketch::pad(1, (3.8, 0.0)),
        sketch::pad(1, (3.8, 3.8)),
    ];
    board.footprints = Arc::new(vec![part(pads)]);
    let options = ecad_route::ManyOptions {
        layers: vec![TOP],
        ..few()
    };
    let many = routed(&board, &options);
    assert_eq!((many.wanted, many.open.len()), (4, 1));
    assert!(many.open[0].shut_in.is_some());
}

#[test]
fn a_track_that_shuts_a_pad_off_from_its_area_makes_room_again() {
    let mut board = common::with_edge();
    let wall = |place, size: At| Pad {
        shape: PadShape::Rect,
        size: (mm(size.0), mm(size.1)),
        ..sketch::pad(0, place)
    };
    // The pad of the area is open to the right only, and there the shortest way of the other net passes.
    let pads = vec![
        sketch::pad(1, (0.0, 0.0)),
        wall((0.0, -1.5), (3.0, 0.4)),
        wall((0.0, 1.5), (3.0, 0.4)),
        wall((-1.5, 0.0), (0.4, 2.2)),
        sketch::pad(2, (1.0, -2.6)),
        sketch::pad(2, (1.0, 2.6)),
        sketch::pad(1, (3.8, 0.0)),
    ];
    board.footprints = Arc::new(vec![part(pads)]);
    board.zones = Arc::new(vec![Arc::new(crate::crossing::area(TOP))]);
    let options = ecad_route::ManyOptions {
        layers: vec![TOP],
        ..few()
    };
    let many = routed(&board, &options);
    assert_eq!(many.open, []);
    assert_eq!(faults(&after(&board, &many)), []);
}
