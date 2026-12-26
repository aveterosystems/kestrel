//! Test points that probes cannot reach well, nets without one, and back drills that do not fit. KiCad has no such
//! checks to compare with, so the answers are worked out by hand.

mod sketch;

use std::sync::Arc;

use ecad_check::drc::{Checked, Kind, Limit, Progress};
use ecad_model::{MM, TestPointChecks};
use ecad_rules::ItemId;
use sketch::*;

/// A part with one round pad 1 mm wide on the top, a test point or not, with a courtyard 2 mm square round it.
fn part(reference: &str, at: (f64, f64), net: u32, is_test_point: bool) -> String {
    let name = ["", "A", "B"][net as usize];
    let property = if is_test_point {
        "(property pad_prop_testpoint)"
    } else {
        ""
    };
    format!(
        "(footprint \"TP\" (layer \"F.Cu\") (at {} {}) (property \"Reference\" \"{reference}\" (at 0 0) (layer \"F.SilkS\"))
        (fp_rect (start -1 -1) (end 1 1) (stroke (width 0.05) (type solid)) (fill no) (layer \"F.CrtYd\"))
        (pad \"1\" smd circle (at 0 0) (size 1 1) {property} (layers \"F.Cu\" \"F.Mask\") (net {net} \"{name}\")))\n",
        at.0, at.1
    )
}

fn found(checked: &Checked, kind: Kind) -> Vec<(Vec<ItemId>, Option<i64>)> {
    let of_kind = checked.findings().into_iter().filter(|f| f.kind == kind);
    of_kind.map(|f| (f.items, f.found)).collect()
}

#[test]
fn test_points_are_checked_only_once_switched_on() {
    // A and B each join two pads. A has a test point 2 mm from another, and 1 mm from the courtyard of R1.
    let body = part("TP1", (0.0, 0.0), 1, true)
        + &part("TP2", (2.0, 0.0), 1, true)
        + &part("R1", (-1.0, 2.5), 1, false)
        + &part("R2", (50.0, 0.0), 2, false)
        + &part("R3", (60.0, 0.0), 2, false);
    let (mut board, settings) = Files::new("test-points", &body, "", "", "[]").load();
    let mut checked = full(&board, &settings);
    for kind in [Kind::UntestedNet, Kind::TestPointSpacing, Kind::TestPointNearPart] {
        assert_eq!(found(&checked, kind), [], "{kind:?} is off");
    }
    board.test_points = Arc::new(TestPointChecks {
        every_net: true,
        apart: true,
        clear_of_parts: true,
        ..TestPointChecks::default()
    });
    assert!(checked.update(&board, &Progress::default()));
    let untested = found(&checked, Kind::UntestedNet);
    assert_eq!(untested.len(), 1, "B alone: {untested:?}");
    assert_eq!(untested[0].0, [ItemId::Pad(3, 0)]);
    assert_eq!(
        found(&checked, Kind::TestPointSpacing),
        [(vec![ItemId::Pad(0, 0), ItemId::Pad(1, 0)], Some(2 * MM))]
    );
    let near = checked
        .findings()
        .into_iter()
        .find(|f| f.kind == Kind::TestPointNearPart)
        .unwrap();
    // From the edge of the pad at 0.5 mm to the corner of the courtyard of R1 at 1.5 mm.
    assert_eq!(
        (near.items, near.wanted),
        (
            vec![ItemId::Pad(0, 0), ItemId::Footprint(2)],
            Some(Limit::AtLeast(1_270_000))
        )
    );
    // The round pad is drawn as a polygon inside its circle.
    assert!(near.found.is_some_and(|d| (d - MM).abs() < 10_000), "{:?}", near.found);
    let close = found(&checked, Kind::TestPointNearPart);
    assert_eq!(
        close.len(),
        1,
        "TP2 is 2 mm from R1, and test points do not count as parts: {close:?}"
    );
    board.test_points = Arc::new(TestPointChecks {
        spacing: 2 * MM,
        part_distance: MM,
        ..(*board.test_points).clone()
    });
    assert!(checked.update(&board, &Progress::default()));
    assert_eq!(found(&checked, Kind::TestPointSpacing), [], "exactly at the limit");
    assert_eq!(found(&checked, Kind::TestPointNearPart), []);
}

#[test]
fn back_drills_that_do_not_fit_the_stack_are_found() {
    let drilled = |to: &str| {
        format!(
            "(via (at 10 0) (size 0.6) (drill 0.3) (tertiary_drill (size 0.5) (layers \"B.Cu\" \"{to}\")) (layers \"F.Cu\" \"B.Cu\") (net 1))\n"
        )
    };
    let fits = check("back-drill", &drilled("In2.Cu"), "");
    assert!(!kinds(&fits).contains(&Kind::BackDrill), "{fits:?}");
    let all = check("back-drill-all", &drilled("F.Cu"), "");
    let found: Vec<_> = all.iter().filter(|f| f.kind == Kind::BackDrill).collect();
    assert_eq!(found.len(), 1, "{all:?}");
    assert_eq!(
        found[0].note.as_deref(),
        Some("A back drill leaves no copper of its hole.")
    );
}
