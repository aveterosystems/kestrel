//! Tracks and vias that lead nowhere.

mod sketch;

use std::sync::Arc;

use ecad_check::drc::{Kind, Progress};
use ecad_model::{Point, Severity, TrackShape, mm};
use sketch::*;

const ON: &str = r#""track_dangling": "warning", "via_dangling": "error""#;

/// What is loose and where, in millimetres.
fn loose(body: &str, rules: &str) -> Vec<(Kind, f64, f64, Severity)> {
    let (board, settings) = Files::new("loose", body, rules, ON, "[]").load();
    let found = full(&board, &settings).findings().into_iter();
    let place = |at: Point| (at.x as f64 / 1e6, at.y as f64 / 1e6);
    found
        .map(|f| (f.kind, place(f.at).0, place(f.at).1, f.severity))
        .collect()
}

#[test]
fn an_end_that_meets_nothing_is_loose() {
    let corner = track(1, (0.0, 0.0), (9.0, 0.0)) + &track(1, (9.0, 0.0), (9.0, 9.0));
    let start = (Kind::DanglingTrack, 0.0, 0.0, Severity::Warning);
    let end = (Kind::DanglingTrack, 9.0, 9.0, Severity::Warning);
    assert_eq!(loose(&corner, ""), [start, end]);
    // A pad at one end and a filled zone at the other hold them.
    let part = format!("(footprint \"X\" (layer \"F.Cu\") (at 0 0) {})", pad(1));
    let pour = zone(1, &[(8.0, 8.0), (12.0, 8.0), (12.0, 12.0), (8.0, 12.0)]);
    assert_eq!(loose(&(corner + &part + &pour), ""), []);
}

#[test]
fn a_via_needs_copper_on_two_layers() {
    let part = |layer: &str| {
        let pad = pad(1).replace("\"F.Cu\" \"F.Mask\"", &format!("\"{layer}\""));
        format!("(footprint \"X\" (layer \"F.Cu\") (at 0 0) {pad})")
    };
    let top = via(1, (0.0, 0.0), 0.6, 0.3) + &part("F.Cu");
    let found = (Kind::DanglingVia, 0.0, 0.0, Severity::Error);
    assert_eq!(loose(&top, ""), [found]);
    assert_eq!(loose(&(top.clone() + &part("B.Cu")), ""), []);
    // A via without a net that joins nothing is there on purpose.
    assert_eq!(loose(&via(0, (0.0, 0.0), 0.6, 0.3), ""), []);
    assert_eq!(loose(&via(1, (0.0, 0.0), 0.6, 0.3), ""), [found]);

    let rule = "(rule left (constraint via_dangling) (condition \"A.Position_X < 5mm\") (severity ignore))";
    assert_eq!(loose(&top, rule), []);
    assert_eq!(loose(&via(1, (6.0, 0.0), 0.6, 0.3), rule).len(), 1);
}

#[test]
fn opening_a_ring_leaves_two_ends_loose() {
    let corners = [(0.0, 0.0), (9.0, 0.0), (9.0, 9.0)];
    let ring: String = (0..3).map(|n| track(1, corners[n], corners[(n + 1) % 3])).collect();
    let far_away = track(2, (0.0, 50.0), (9.0, 50.0));
    let (mut board, settings) = Files::new("ring", &(ring + &far_away), "", ON, "[]").load();
    let mut checked = full(&board, &settings);
    assert_eq!(kinds(&checked.findings()), [Kind::DanglingTrack]);
    let TrackShape::Line { end, .. } = &mut Arc::make_mut(&mut board.tracks)[2].shape else {
        panic!("a straight track");
    };
    *end = Point::new(mm(0.0), mm(5.0));
    assert!(checked.update(&board, &Progress::default()));
    assert_eq!(checked.findings().len(), 3);
    assert_eq!(checked.findings(), full(&board, &settings).findings());
}
