//! Which area gets the copper, and how far it reaches.

mod small_board;

use std::f64::consts::PI;
use std::sync::Arc;

use ecad_model::*;
use ecad_rules::ItemId;
use small_board::*;

fn near(value: f64, exact: f64, within: f64) {
    assert!((value - exact).abs() < within, "{value} is not {exact}");
}

/// What rounding every corner by half the smallest width takes off a box, but for the last few
/// thousandths, because an arc is made of straight lines.
fn lost_in_corners() -> f64 {
    let radius = WIDTH as f64 / 2e6 - 0.001;
    (4.0 - PI) * radius * radius
}

#[test]
fn an_area_alone_fills_its_outline() {
    let mut small = SmallBoard::new();
    let id = small.add_area(area(1, 0, square((2.0, 2.0), (12.0, 12.0))));
    near(copper(&small.fill(), id), 100.0 - lost_in_corners(), 0.004);
}

#[test]
fn copper_ends_before_the_edge_of_the_board() {
    let mut small = SmallBoard::new();
    let id = small.add_area(area(1, 0, square((-5.0, -5.0), (25.0, 25.0))));
    let filled = small.fill();
    near(copper(&filled, id), 19.0 * 19.0 - lost_in_corners(), 0.05);
    assert!(!has(&filled, id, 0.5, 10.0) && has(&filled, id, 0.502, 10.0));
}

#[test]
fn the_higher_priority_goes_first() {
    let mut small = SmallBoard::new();
    let low = small.add_area(area(1, 1, square((2.0, 2.0), (12.0, 12.0))));
    let high = small.add_area(area(2, 2, square((8.0, 0.6), (18.0, 14.0))));
    let filled = small.fill();
    near(copper(&filled, high), 10.0 * 13.4 - lost_in_corners(), 0.004);
    assert!(has(&filled, low, 7.79, 5.0) && !has(&filled, low, 7.8, 5.0));
}

#[test]
fn the_greater_uuid_goes_first_between_equals() {
    let goes_first = |first: u128, later: u128| {
        let mut small = SmallBoard::new();
        let mut zones = [
            area(1, 0, square((2.0, 2.0), (12.0, 12.0))),
            area(2, 0, square((8.0, 2.0), (18.0, 12.0))),
        ];
        (zones[0].uuid, zones[1].uuid) = (first, later);
        let [first, later] = zones.map(|zone| small.add_area(zone));
        let filled = small.fill();
        assert!(has(&filled, first, 8.1, 5.0) != has(&filled, later, 8.1, 5.0));
        has(&filled, first, 8.1, 5.0)
    };
    assert!(goes_first(2, 1) && !goes_first(1, 2) && !goes_first(0, 0));
}

#[test]
fn areas_of_one_net_share_a_side_without_a_gap() {
    let mut small = SmallBoard::new();
    let low = small.add_area(area(1, 0, square((2.0, 2.0), (12.0, 12.0))));
    let high = small.add_area(area(1, 1, square((8.0, 2.0), (18.0, 12.0))));
    let filled = small.fill();
    assert!(has(&filled, low, 7.999, 5.0) && !has(&filled, low, 8.001, 5.0));
    assert!(has(&filled, high, 8.001, 5.0));
    // Where they meet the corners stay sharp, so that no notch is left.
    assert!(has(&filled, low, 7.999, 2.001) && has(&filled, high, 8.001, 2.001));
}

#[test]
fn a_rule_area_keeps_copper_out_on_its_own_layers() {
    let mut small = SmallBoard::new();
    let mut zone = area(1, 0, square((2.0, 2.0), (12.0, 12.0)));
    zone.layers.insert(BOTTOM);
    let id = small.add_area(zone);
    let mut rule = area(0, 0, square((5.0, 5.0), (7.0, 7.0)));
    rule.keepout = Some(Keepout {
        copper: true,
        ..Default::default()
    });
    small.add_area(rule);
    let filled = small.fill();
    assert!(has(&filled, id, 4.999, 6.0) && !has(&filled, id, 5.001, 6.0));
    near(copper(&filled, id), 200.0 - 4.0 - 2.0 * lost_in_corners(), 0.008);
}

#[test]
fn corners_are_cut_or_rounded() {
    let filled = |corners| {
        let mut small = SmallBoard::new();
        let mut zone = area(1, 0, square((2.0, 2.0), (12.0, 12.0)));
        zone.pour.corners = corners;
        let id = small.add_area(zone);
        copper(&small.fill(), id)
    };
    near(filled(Corners::Chamfer(MM)), 98.0, 0.02);
    near(filled(Corners::Fillet(MM)), 100.0 - (4.0 - PI), 0.03);
}

/// An area cut in two by a track, with a pad of its own net on the left.
fn cut_in_two(islands: Islands) -> (SmallBoard, ItemId) {
    let mut small = SmallBoard::new();
    let mut zone = area(1, 1, square((2.0, 2.0), (12.0, 12.0)));
    zone.pour.islands = islands;
    let id = small.add_area(zone);
    small.add_track(2, (9.0, 1.0), (9.0, 13.0));
    small.add_pads(vec![pad(1, Point::mm(4.0, 5.0), 1.0)]);
    (small, id)
}

#[test]
fn islands_go_when_the_area_says_so() {
    let right = |islands| {
        let (small, id) = cut_in_two(islands);
        let filled = small.fill();
        assert!(has(&filled, id, 8.0, 8.0));
        has(&filled, id, 11.0, 8.0)
    };
    // The piece on the right has about 26 mm².
    assert!(!right(Islands::Remove) && right(Islands::Keep));
    assert!(right(Islands::RemoveBelow(25e12)) && !right(Islands::RemoveBelow(28e12)));
}

#[test]
fn a_via_holds_copper_only_where_its_ring_is_left() {
    let right = |machining| {
        let (mut small, id) = cut_in_two(Islands::Remove);
        // A via leads from there to a pad on the other side.
        small.add_via(1, Point::mm(11.0, 8.0));
        Arc::make_mut(&mut small.board.vias)[0].machining = machining;
        let mut below = pad(1, Point::mm(11.0, 8.0), 1.0);
        below.layers = LayerSet::from_iter([BOTTOM]);
        small.add_pads(vec![below]);
        has(&small.fill(), id, 11.0, 11.0)
    };
    assert!(right(None) && !right(drilled_out(MM / 2)));
}

#[test]
fn an_area_that_holds_on_to_nothing_stays() {
    let (mut small, id) = cut_in_two(Islands::Remove);
    small.board.footprints = Default::default();
    let filled = small.fill();
    assert!(has(&filled, id, 8.0, 8.0) && has(&filled, id, 11.0, 8.0));
    assert!(filled.fills(id).iter().all(|f| f.island));
}

#[test]
fn a_lower_area_uses_the_room_of_an_island() {
    let (mut small, high) = cut_in_two(Islands::Remove);
    let mut lower = area(3, 0, square((1.0, 1.0), (19.0, 19.0)));
    lower.pour.islands = Islands::Keep;
    let low = small.add_area(lower);
    let filled = small.fill();
    assert!(!has(&filled, high, 11.0, 8.0) && has(&filled, low, 11.0, 8.0));
    assert!(has(&filled, high, 8.0, 8.0) && !has(&filled, low, 8.0, 8.0));
}

#[test]
fn an_area_in_a_footprint_is_filled_too() {
    let mut small = SmallBoard::new();
    let round = small.add_area(area(1, 5, square((2.0, 2.0), (12.0, 12.0))));
    small.add_pads(vec![pad(1, Point::mm(4.0, 5.0), 1.0)]);
    let footprint = Arc::make_mut(&mut Arc::make_mut(&mut small.board.footprints)[0]);
    let mut zone = area(1, 6, square((3.0, 4.0), (6.0, 6.0)));
    zone.join = PadJoin::Solid;
    footprint.zones.push(Arc::new(zone));
    let filled = small.fill();
    let inner = ItemId::FootprintZone(0, 0);
    assert!(has(&filled, inner, 5.0, 5.0) && !has(&filled, round, 5.0, 5.0));
    assert!(has(&filled, round, 7.0, 7.0));
}

#[test]
fn a_teardrop_covers_its_pad_and_goes_before_everything() {
    let mut small = SmallBoard::new();
    let plane = small.add_area(area(2, 9, square((2.0, 2.0), (12.0, 12.0))));
    small.add_pads(vec![pad(1, Point::mm(6.0, 6.0), 1.0), pad(2, Point::mm(3.0, 3.0), 1.0)]);
    let mut drop = area(1, 0, square((6.0, 5.7), (8.0, 6.3)));
    drop.teardrop = true;
    let drop = small.add_area(drop);
    let filled = small.fill();
    assert!(has(&filled, drop, 6.2, 6.0) && has(&filled, drop, 7.8, 6.0));
    assert!(!has(&filled, plane, 8.19, 6.0) && has(&filled, plane, 8.21, 6.0));
}
