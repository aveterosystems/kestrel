//! The project's own rules, followed by the copper.

mod small_board;

use std::sync::Arc;

use ecad_fill::Filled;
use ecad_model::*;
use ecad_rules::ItemId;
use small_board::*;

/// An area of net 1 with a pad and a track of its own net and a track of another, by some rules.
fn by_rules(rules: &str) -> (Filled, ItemId) {
    let mut small = SmallBoard::new();
    let id = small.add_area(area(1, 0, square((2.0, 2.0), (18.0, 18.0))));
    small.add_pads(vec![pad(1, Point::mm(5.0, 5.0), 2.0)]);
    small.add_track(1, (10.0, 5.0), (15.0, 5.0));
    small.add_track(2, (10.0, 10.0), (15.0, 10.0));
    let courtyard = Layer {
        name: "F.CrtYd".into(),
        title: None,
        kind: LayerKind::Courtyard,
        side: Side::Top,
    };
    Arc::make_mut(&mut small.board.layers).push(courtyard);
    let box_round_pad = Shape {
        kind: ShapeKind::Rect {
            a: Point::mm(3.0, 3.0),
            b: Point::mm(7.0, 7.0),
            radius: 0,
        },
        layer: LayerId(3),
        ..small.board.shapes[0].clone()
    };
    Arc::make_mut(&mut Arc::make_mut(&mut small.board.footprints)[0])
        .shapes
        .push(box_round_pad);
    // It forbids nothing, and rules can name it.
    small.add_area(Zone {
        name: Some("here".into()),
        keepout: Some(Keepout::default()),
        ..area(0, 0, square((9.0, 8.0), (16.0, 12.0)))
    });
    small.settings.custom_rules = Some(format!("(version 1)\n{rules}").into());
    assert!(small.rules().problems().is_empty(), "{:?}", small.rules().problems());
    (small.fill(), id)
}

#[test]
fn clearances_come_from_the_rules_of_the_project() {
    let (plain, id) = by_rules("");
    assert!(has(&plain, id, 12.0, 10.31) && has(&plain, id, 12.0, 5.0));
    let rule = "(rule wide (condition \"A.Type == 'Track'\") (constraint clearance (min 1mm)))";
    let (wide, id) = by_rules(rule);
    assert!(!has(&wide, id, 12.0, 11.09) && has(&wide, id, 12.0, 11.11));
    // Nothing between things of one net.
    assert!(has(&wide, id, 12.0, 5.0));
}

#[test]
fn an_area_that_reaches_into_another_keeps_the_greater_distance() {
    let rule = |clearance| {
        let condition = "(condition \"A.intersectsArea('here') && A.Type == 'Zone'\")";
        by_rules(&format!(
            "(rule near {condition} (constraint clearance (min {clearance}mm)))"
        ))
    };
    let (wide, id) = rule(1.0);
    assert!(!has(&wide, id, 12.0, 11.09) && has(&wide, id, 12.0, 11.11));
    // KiCad does not find the area there before it is filled, and stays with the usual 0.2 mm.
    let (narrow, id) = rule(0.05);
    assert!(!has(&narrow, id, 12.0, 10.29) && has(&narrow, id, 12.0, 10.31));
}

#[test]
fn a_physical_clearance_counts_on_the_same_net_too() {
    let rule = "(rule apart (condition \"A.Type == 'Track'\") (constraint physical_clearance (min 1mm)))";
    let (filled, id) = by_rules(rule);
    for y in [5.0, 10.0] {
        assert!(!has(&filled, id, 12.0, y + 1.09) && has(&filled, id, 12.0, y + 1.11));
    }
}

#[test]
fn a_physical_clearance_to_a_footprint_goes_round_its_courtyard() {
    let rule = "(rule apart (condition \"A.Type == 'Footprint'\") (constraint physical_clearance (min 1mm)))";
    let (filled, id) = by_rules(rule);
    assert!(!has(&filled, id, 7.98, 5.0) && has(&filled, id, 8.01, 5.0));
}

#[test]
fn how_pads_join_comes_from_the_rules_of_the_project() {
    // Between the spokes, close to the pad.
    let (plain, id) = by_rules("");
    assert!(!has(&plain, id, 6.25, 5.0) && has(&plain, id, 6.55, 5.0));
    let (solid, id) = by_rules("(rule solid (constraint zone_connection solid))");
    assert!(has(&solid, id, 6.25, 5.0));
    let (wide, id) = by_rules("(rule gap (constraint thermal_relief_gap (min 1mm)))");
    assert!(!has(&wide, id, 6.95, 5.0) && has(&wide, id, 7.05, 5.0));
    // From the middle of the pad to a corner of the box round it.
    let spoke = |filled: &Filled, off: f64| has(filled, id, 5.0 + 0.8839 - off, 5.0 + 0.8839 + off);
    assert!(spoke(&plain, 0.17) && !spoke(&plain, 0.18));
    let (thick, _) = by_rules("(rule spoke (constraint thermal_spoke_width (min 0.3mm) (opt 1mm)))");
    assert!(spoke(&thick, 0.35) && !spoke(&thick, 0.36));
}
