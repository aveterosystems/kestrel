//! How pads join the copper round them, and how other things are kept away from.

mod small_board;

use ecad_fill::Filled;
use ecad_model::*;
use ecad_rules::ItemId;
use small_board::*;

/// A plane with a pad of 2 mm of the same net at 7, 7.
fn plane_with(pad: Pad, joining: PadJoining, change: impl FnOnce(&mut Zone)) -> (Filled, ItemId) {
    let mut small = SmallBoard::new();
    let mut zone = area(1, 0, square((2.0, 2.0), (12.0, 12.0)));
    change(&mut zone);
    let id = small.add_area(zone);
    small.add_pads(vec![Pad { joining, ..pad }]);
    (small.fill(), id)
}

fn middle() -> Pad {
    pad(1, Point::mm(7.0, 7.0), 2.0)
}

/// Whether there is copper in the gap round the pad, at an angle in degrees.
fn bridged(filled: &Filled, area: ItemId, angle: f64) -> bool {
    let (sin, cos) = angle.to_radians().sin_cos();
    has(filled, area, 7.0 + 1.25 * cos, 7.0 + 1.25 * sin)
}

#[test]
fn spokes_stand_at_the_angle_asked_for() {
    for asked in [None, Some(0.0), Some(20.0)] {
        let joining = PadJoining {
            spoke_angle: asked,
            ..Default::default()
        };
        let (filled, id) = plane_with(middle(), joining, |_| ());
        let first = asked.unwrap_or(45.0);
        for quarter in 0..4 {
            // Angles in a file go against the clock, and y goes down.
            let spoke = quarter as f64 * 90.0 - first;
            assert!(bridged(&filled, id, spoke), "{asked:?} {quarter}");
            assert!(!bridged(&filled, id, spoke + 45.0), "{asked:?} {quarter}");
        }
    }
}

#[test]
fn spokes_are_as_wide_as_asked_for() {
    let joining = PadJoining {
        spoke_angle: Some(0.0),
        spoke_width: Some(MM),
        gap: Some(MM),
        ..Default::default()
    };
    let (filled, id) = plane_with(middle(), joining, |_| ());
    assert!(has(&filled, id, 8.5, 7.49) && !has(&filled, id, 8.5, 7.51));
    assert!(!has(&filled, id, 7.0 + 1.98 * 0.707, 7.0 + 1.98 * 0.707));
    // Too thin for the area, so there are none.
    let (filled, id) = plane_with(middle(), PadJoining::default(), |zone| zone.min_width = MM * 3 / 5);
    assert!((0..360).all(|angle| !bridged(&filled, id, angle as f64)));
}

#[test]
fn a_pad_can_be_joined_all_round_or_not_at_all() {
    let round = |join, kind| {
        let joining = PadJoining {
            join: Some(join),
            ..Default::default()
        };
        let mut pad = middle();
        pad.kind = kind;
        let (filled, id) = plane_with(pad, joining, |zone| zone.clearance = MM * 3 / 10);
        (0..360).filter(|&angle| bridged(&filled, id, angle as f64)).count()
    };
    assert_eq!(round(PadJoin::Solid, PadKind::Smd), 360);
    assert_eq!(round(PadJoin::None, PadKind::Smd), 0);
    assert_eq!(round(PadJoin::SpokesOnHoles, PadKind::Smd), 360);
    assert!((1..200).contains(&round(PadJoin::SpokesOnHoles, PadKind::Through)));
}

#[test]
fn a_spoke_that_leads_nowhere_is_left_out() {
    let mut pad = middle();
    pad.at = Point::mm(2.5, 7.0);
    let joining = PadJoining {
        spoke_angle: Some(0.0),
        ..Default::default()
    };
    let (filled, id) = plane_with(pad, joining, |zone| {
        zone.outline = vec![square((2.0, 2.0), (12.0, 12.0))]
    });
    assert!(has(&filled, id, 3.75, 7.0));
    let mut small = SmallBoard::new();
    // Two pads in one place, over a slot of another net that cuts off the spokes on the right.
    let id = small.add_area(area(1, 0, square((2.0, 2.0), (12.0, 12.0))));
    let pad = Pad { joining, ..middle() };
    small.add_pads(vec![pad.clone(), pad]);
    small.add_track(2, (8.7, 5.0), (8.7, 9.0));
    let filled = small.fill();
    assert!(bridged(&filled, id, 180.0) && !bridged(&filled, id, 0.0));
}

#[test]
fn other_nets_and_holes_are_kept_away_from() {
    let mut small = SmallBoard::new();
    let id = small.add_area(area(1, 0, square((2.0, 2.0), (12.0, 12.0))));
    let mut hole = pad(0, Point::mm(4.0, 4.0), 1.0);
    hole.kind = PadKind::Unplated;
    hole.drill = Some((MM, MM));
    hole.layers = LayerSet::default();
    small.add_pads(vec![pad(2, Point::mm(7.0, 7.0), 2.0), hole]);
    small.add_track(2, (4.0, 10.0), (9.0, 10.0));
    let filled = small.fill();
    // 1.2 mm from the middle of the pad, 0.3 from the track and 0.7 from the hole.
    assert!(!has(&filled, id, 8.2, 7.0) && has(&filled, id, 8.21, 7.0));
    assert!(!has(&filled, id, 6.0, 9.7) && has(&filled, id, 6.0, 9.695));
    assert!(!has(&filled, id, 4.7, 4.0) && has(&filled, id, 4.71, 4.0));
}

#[test]
fn copper_is_kept_away_from_as_it_is_on_the_layer_of_the_area() {
    let mut small = SmallBoard::new();
    let ids = [TOP, BOTTOM].map(|layer| {
        let mut zone = area(1, 0, square((2.0, 2.0), (12.0, 12.0)));
        zone.layers = LayerSet::from_iter([layer]);
        small.add_area(zone)
    });
    let mut other = pad(2, Point::mm(7.0, 7.0), 2.0);
    other.kind = PadKind::Through;
    other.drill = Some((MM / 2, MM / 2));
    other.layers = LayerSet::from_iter([TOP, BOTTOM]);
    other.others = vec![PadLook {
        layers: LayerSet::from_iter([BOTTOM]),
        shape: PadShape::Rect,
        size: (4 * MM, MM),
        offset: Point::mm(1.0, 0.0),
    }];
    small.add_pads(vec![other]);
    let filled = small.fill();
    // Round on the top, and on the bottom a box from 6 to 10 mm that is 1 mm high.
    assert!(!has(&filled, ids[0], 7.0, 8.19) && has(&filled, ids[0], 7.0, 8.21));
    assert!(has(&filled, ids[0], 9.0, 7.0) && !has_on(BOTTOM, &filled, ids[1], 10.19, 7.0));
    assert!(!has_on(BOTTOM, &filled, ids[1], 7.0, 7.69) && has_on(BOTTOM, &filled, ids[1], 7.0, 7.71));
}

#[test]
fn a_hole_that_is_drilled_out_again_is_kept_away_from() {
    let mut pad = middle();
    (pad.kind, pad.drill) = (PadKind::Through, Some((MM, MM)));
    pad.machining = drilled_out(3 * MM);
    let joining = PadJoining {
        join: Some(PadJoin::Solid),
        ..Default::default()
    };
    let (filled, id) = plane_with(pad, joining, |_| ());
    let reach = (0..500).find(|&n| has(&filled, id, 7.0 + n as f64 / 100.0, 7.0));
    // It is 1.5 mm to its wall, and then comes the distance to a hole.
    assert!(reach.is_some_and(|reach| (165..180).contains(&reach)), "{reach:?}");
}

#[test]
fn a_hatch_has_its_grid_its_border_and_rings() {
    let mut small = SmallBoard::new();
    let mut zone = area(1, 0, square((2.0, 2.0), (12.0, 12.0)));
    zone.pour.style = PourStyle::Hatched(Hatch {
        width: MM / 2,
        gap: MM / 2,
        ..Default::default()
    });
    let id = small.add_area(zone);
    let filled = small.fill();
    // One hole of a quarter in every square millimetre, but for a border.
    let share = copper(&filled, id) / 100.0;
    assert!((0.75..0.80).contains(&share), "{share}");
    assert!((0..1000).all(|n| has(&filled, id, 2.2, 2.2 + n as f64 * 0.0095)));
    let across = (0..100)
        .filter(|&n| has(&filled, id, 6.0 + n as f64 / 100.0, 6.25))
        .count();
    let along = (0..100)
        .filter(|&n| has(&filled, id, 6.75, 6.0 + n as f64 / 100.0))
        .count();
    assert!(across.min(along) >= 45 && across.min(along) <= 55, "{across} {along}");

    small.add_pads(vec![middle()]);
    let filled = small.fill();
    let ring = |angle: i32| {
        let (sin, cos) = (angle as f64).to_radians().sin_cos();
        has(&filled, id, 7.0 + 1.75 * cos, 7.0 + 1.75 * sin)
    };
    assert!((0..360).all(ring));
    assert!((0..360).any(|angle| bridged(&filled, id, angle as f64)));
}
