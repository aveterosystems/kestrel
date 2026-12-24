//! How far it is along the surface, against exact lengths and against those that the tests of KiCad ask for.

mod boards;
mod sketch;

use std::sync::Arc;

use boards::{corpus, draw};
use ecad_check::drc::{Checked, Finding, Kind, Progress};
use ecad_model::{Point, TrackShape, mm};
use ecad_rules::Rules;
use sketch::*;

const OUTSIDE: &str = "gr_rect (start -60 -60) (end 60 60)";

/// The lengths in millimetres of the ways between A and B that are shorter than `asked` millimetres.
fn lengths(body: &str, asked: f64) -> Vec<f64> {
    let condition = "A.NetName == 'A' && B.NetName == 'B'";
    let rule = format!("(rule far (constraint creepage (min {asked}mm)) (condition \"{condition}\"))");
    let body = drawn("Edge.Cuts", OUTSIDE) + body;
    let found = check("creepage", &body, &rule).into_iter();
    let length = |f: Finding| f.found.unwrap() as f64 / 1e6;
    found.filter(|f| f.kind == Kind::Creepage).map(length).collect()
}

fn assert_length(body: &str, expected: f64) {
    let found = lengths(body, 20.0);
    assert!(
        found.len() == 1 && (found[0] - expected).abs() < 1e-5,
        "{found:?} for {expected}"
    );
    assert!(lengths(body, expected - 1e-4).is_empty(), "just far enough");
}

/// Two tracks 3 mm apart, so with 2.8 mm between them.
fn tracks() -> String {
    track(1, (0.0, 0.0), (10.0, 0.0)) + &track(2, (0.0, 3.0), (10.0, 3.0))
}

/// Two vias 6 mm apart with an unplated hole between them.
fn round_hole(size: &str) -> String {
    let hole = format!("(pad \"\" np_thru_hole oval (at 0 0) (size {size}) (drill oval {size}) (layers \"*.Cu\"))");
    let vias = via(1, (-3.0, 0.0), 1.0, 0.5) + &via(2, (3.0, 0.0), 1.0, 0.5);
    format!("(footprint \"H\" (layer \"F.Cu\") (at 0 0) {hole}) {vias}")
}

#[test]
fn a_way_goes_straight_when_nothing_is_between() {
    assert_length(&tracks(), 2.8);
    // Over a track in between it is not one way, but two.
    let between = track(3, (-50.0, 1.5), (50.0, 1.5));
    assert!(lengths(&(tracks() + &between), 20.0).is_empty());
}

#[test]
fn a_way_goes_round_the_corners_of_a_cut_out() {
    let cut_out = drawn("Edge.Cuts", "gr_rect (start -5 1) (end 16 2)");
    assert_length(&(tracks() + &cut_out), 2.0 * 26f64.sqrt() - 0.2 + 1.0);
}

#[test]
fn a_way_lies_on_the_edge_of_round_holes() {
    // Two lines that touch the hole, and the arc between.
    let arc = std::f64::consts::PI - 2.0 * (1.0f64 / 3.0).acos();
    assert_length(&round_hole("2 2"), 2.0 * 8f64.sqrt() - 1.0 + arc);

    // The middle of the round end is 1.5 mm to the side.
    let away = 11.25f64.sqrt();
    let arc = 2.0 * ((-1.5 / away).acos() - (0.5 / away).acos());
    assert_length(&round_hole("1 4"), 2.0 * 11f64.sqrt() - 1.0 + 0.5 * arc);
}

#[test]
fn a_way_from_the_middle_of_a_track_leaves_it_at_a_right_angle() {
    let hole = "(footprint \"H\" (layer \"F.Cu\") (at 0 2) (pad \"\" np_thru_hole circle (at 0 0) (size 2 2) (drill 2)
        (layers \"*.Cu\")))";
    let tracks = track(1, (-20.0, 0.0), (0.0, 0.0)) + &track(2, (-0.5, 4.0), (0.5, 4.0));
    // Up beside the hole, a quarter round it and less, and on to the end of the other track.
    let (across, up) = (-0.5f64, 2.0f64);
    let away = across.hypot(up);
    let turned = std::f64::consts::FRAC_PI_2 - (across.atan2(up).abs() + (1.0 / away).acos());
    assert_length(&(tracks + hole), 2.0 - 0.1 + turned + (away * away - 1.0).sqrt() - 0.1);
}

#[test]
fn the_edge_has_to_close_and_edits_count() {
    let rule = "(rule far (constraint creepage (min 5mm)))";
    let body = tracks() + &drawn("Edge.Cuts", "gr_line (start -20 -20) (end 20 -20)");
    assert!(!kinds(&check("open", &body, rule)).contains(&Kind::Creepage));

    let (mut board, settings) = Files::new("moved", &tracks(), rule, "", "[]").load();
    let mut checked = full(&board, &settings);
    assert_eq!(kinds(&checked.findings()), [Kind::Creepage]);
    let TrackShape::Line { start, end } = &mut Arc::make_mut(&mut board.tracks)[1].shape else {
        panic!("a straight track");
    };
    let by = Point::new(0, mm(4.0));
    (*start, *end) = (*start + by, *end + by);
    assert!(checked.update(&board, &Progress::default()));
    assert_eq!(checked.findings(), []);
}

#[test]
fn two_holes_that_overlap_are_one() {
    let hole = |y: f64| format!("(pad \"\" np_thru_hole circle (at 0 {y}) (size 2 2) (drill 2) (layers \"*.Cu\"))");
    let vias = via(1, (-3.0, 0.0), 1.0, 0.5) + &via(2, (3.0, 0.0), 1.0, 0.5);
    let body = format!(
        "(footprint \"H\" (layer \"F.Cu\") (at 0 0) {} {}) {vias}",
        hole(-0.9),
        hole(0.7)
    );
    // Round the lower one, whose middle is 0.7 mm to the side, and not through the hole along its edge.
    let away = 3.0f64.hypot(0.7);
    let arc = 2.0 * ((-0.7 / away).acos() - (1.0 / away).acos());
    assert_length(&body, 2.0 * (away * away - 1.0).sqrt() - 1.0 + arc);
}

#[test]
fn a_way_does_not_cut_through_where_two_cut_outs_overlap() {
    // Together they are a slot from -5 to 16.
    let left = drawn("Edge.Cuts", "gr_rect (start -5 1) (end 6 2)");
    let right = drawn("Edge.Cuts", "gr_rect (start 4 1.2) (end 16 1.8)");
    assert_length(&(tracks() + &left + &right), 2.0 * 26f64.sqrt() - 0.2 + 1.0);
}

/// A board of KiCad's own tests, how many ways its tests ask for at least, and between what lengths in millimetres they
/// have to be. KiCad 10.0.0 fails most of these tests, which came with later corrections.
const TESTED: [(&str, usize, f64, f64); 11] = [
    ("creepage/creepage", 1, 0.0, 8.0),
    ("creepage/creepage_malformed_edge", 1, 0.0, 8.0),
    ("issue20480/issue20480", 1, 5.0, 5.5),
    ("issue23389/issue23389", 4, 0.0, 5.0),
    ("issue23578/issue23578", 1, 0.0, 5.0),
    ("issue24286/issue24286", 1, 0.0, 4.0),
    ("issue24523/issue24523", 1, 0.0, 4.0),
    ("issue24597/issue24597", 1, 2.78, 2.86),
    ("issue24875/issue24875", 1, 3.0, 4.0),
    ("issue24875_capstraight/issue24875_capstraight", 1, 2.0, 2.6),
    ("issue24885/issue24885", 1, 2.5, 4.5),
];

#[test]
#[ignore = "needs the corpus"]
fn ways_are_as_long_as_the_tests_of_kicad_say() {
    for (name, count, least, most) in TESTED {
        let path = corpus()
            .join("kicad/qa/data/pcbnew")
            .join(name)
            .with_extension("kicad_pcb");
        let loaded = ecad_kicad::load_board(&path).unwrap();
        let settings = ecad_kicad::load_settings(&path, &loaded).unwrap();
        let checked = Checked::new(Rules::new(&loaded.board, &settings, draw), &Progress::default()).unwrap();
        let found = checked.findings().into_iter().filter(|f| f.kind == Kind::Creepage);
        let lengths: Vec<f64> = found.map(|f| f.found.unwrap() as f64 / 1e6).collect();
        println!("{name}: {lengths:.3?}");
        assert!(lengths.len() >= count, "{name}: {lengths:?}");
        assert!(
            lengths.iter().all(|length| (least..most).contains(length)),
            "{name}: {lengths:?}"
        );
    }
}
