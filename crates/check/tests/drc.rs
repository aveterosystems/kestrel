//! Design rule checks on boards of a few items each, where it is plain what is wrong.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ecad_check::drc::{Checked, Finding, Kind, Limit, Progress};
use ecad_model::{Board, DesignSettings, Footprint, Point, Severity, Text, TrackShape, mm};
use ecad_rules::shape::Strokes;
use ecad_rules::{Reason, Rules};

const START: &str = r#"(kicad_pcb (version 20241229) (generator "test") (general (thickness 1.6))
    (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user) (5 "F.SilkS" user)
        (25 "Edge.Cuts" user) (31 "F.CrtYd" user "F.Courtyard"))
    (net 0 "") (net 1 "A") (net 2 "B") (net 3 "D_P") (net 4 "D_N")"#;

const PROJECT: &str = r#"{"board": {"design_settings": {
    "rules": {"min_clearance": 0.0, "min_track_width": 0.15, "min_via_annular_width": 0.1, "min_via_diameter": 0.4,
        "min_through_hole_diameter": 0.2, "min_hole_to_hole": 0.25, "min_copper_edge_clearance": 0.5,
        "min_hole_clearance": 0.2, "min_connection": 0.2},
    "rule_severities": SEVERITIES, "drc_exclusions": EXCLUSIONS}},
    "net_settings": {"classes": [{"name": "Default", "clearance": 0.2, "track_width": 0.2}]}}"#;

/// A board with its project, as files that go away again.
struct Files(PathBuf);

impl Files {
    fn new(name: &str, body: &str, rules: &str, severities: &str, exclusions: &str) -> Self {
        // Tests run side by side, and some use the same board.
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let (process, count) = (std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
        let folder = std::env::temp_dir().join(format!("ecad-check-{process}-{count}-{name}"));
        std::fs::create_dir_all(&folder).unwrap();
        let project = PROJECT
            .replace("SEVERITIES", severities)
            .replace("EXCLUSIONS", exclusions);
        let edge = match body.contains("Edge.Cuts") {
            true => String::new(),
            false => drawn("Edge.Cuts", "gr_rect (start -20 -20) (end 120 120)"),
        };
        std::fs::write(folder.join("board.kicad_pcb"), format!("{START}\n{edge}{body})")).unwrap();
        std::fs::write(folder.join("board.kicad_pro"), project).unwrap();
        std::fs::write(folder.join("board.kicad_dru"), format!("(version 1)\n{rules}")).unwrap();
        Self(folder)
    }

    fn load(&self) -> (Board, DesignSettings) {
        let path = self.0.join("board.kicad_pcb");
        let loaded = ecad_kicad::load_board(&path).unwrap();
        let settings = ecad_kicad::load_settings(&path, &loaded).unwrap();
        (loaded.board, settings)
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn no_text(_: &Board, _: &Text, _: Option<&Footprint>) -> Strokes {
    Strokes::default()
}

fn full(board: &Board, settings: &DesignSettings) -> Checked {
    Checked::new(Rules::new(board, settings, no_text), &Progress::default()).unwrap()
}

fn check(name: &str, body: &str, rules: &str) -> Vec<Finding> {
    let (board, settings) = Files::new(name, body, rules, "{}", "[]").load();
    let checked = full(&board, &settings);
    assert!(checked.rules().problems().is_empty());
    checked.findings()
}

fn kinds(findings: &[Finding]) -> Vec<Kind> {
    findings.iter().map(|f| f.kind).collect()
}

fn track(net: u32, from: (f64, f64), to: (f64, f64)) -> String {
    wide_track(net, from, to, 0.2)
}

fn wide_track(net: u32, from: (f64, f64), to: (f64, f64), width: f64) -> String {
    let ((a, b), (c, d)) = (from, to);
    let uuid = format!("0a-{net}-{a}-{b}");
    format!("(segment (start {a} {b}) (end {c} {d}) (width {width}) (layer \"F.Cu\") (net {net}) (uuid \"{uuid}\"))\n")
}

fn via(net: u32, (x, y): (f64, f64), size: f64, drill: f64) -> String {
    format!("(via (at {x} {y}) (size {size}) (drill {drill}) (layers \"F.Cu\" \"B.Cu\") (net {net}))\n")
}

/// A zone that is filled with one piece.
fn zone(net: u32, fill: &[(f64, f64)]) -> String {
    let points: String = fill.iter().map(|(x, y)| format!("(xy {x} {y})")).collect();
    format!(
        "(zone (net {net}) (net_name \"A\") (layer \"F.Cu\") (hatch edge 0.5) (connect_pads yes (clearance 0.2))
        (min_thickness 0.1) (fill yes) (polygon (pts {points})) (filled_polygon (layer \"F.Cu\") (pts {points})))\n"
    )
}

fn drawn(layer: &str, shape: &str) -> String {
    format!("({shape} (stroke (width 0.1) (type solid)) (fill no) (layer \"{layer}\"))\n")
}

/// A round pad 1 mm wide, on the net `A` or none.
fn pad(net: u32) -> String {
    let name = if net == 1 { "A" } else { "" };
    format!("(pad \"1\" smd circle (at 0 0) (size 1 1) (layers \"F.Cu\" \"F.Mask\") (net {net} \"{name}\"))\n")
}

#[test]
fn tracks_that_are_too_near_say_how_near_and_who_minds() {
    let body = track(1, (0.0, 0.0), (10.0, 0.0)) + &track(2, (0.0, 0.25), (10.0, 0.25));
    let found = check("near", &body, "");
    assert_eq!(kinds(&found), [Kind::Clearance]);
    assert_eq!(
        (found[0].wanted, found[0].found),
        (Some(Limit::AtLeast(mm(0.2))), Some(mm(0.05)))
    );
    assert!(matches!(found[0].reason, Reason::Class(0, _)));

    // One net may touch itself, and just enough is enough.
    let body = track(1, (0.0, 0.0), (10.0, 0.0)) + &track(1, (0.0, 0.25), (10.0, 0.25));
    assert_eq!(kinds(&check("one-net", &body, "")), []);
    let body = track(1, (0.0, 0.0), (10.0, 0.0)) + &track(2, (0.0, 0.4), (10.0, 0.4));
    assert_eq!(kinds(&check("enough", &body, "")), []);
}

#[test]
fn copper_of_two_nets_that_touches_is_a_short() {
    let crossing = track(1, (0.0, 0.0), (10.0, 0.0)) + &track(2, (5.0, -5.0), (5.0, 5.0));
    assert_eq!(kinds(&check("crossing", &crossing, "")), [Kind::TracksCrossing]);
    let onto_via = track(1, (0.0, 0.0), (10.0, 0.0)) + &via(2, (10.0, 0.0), 0.8, 0.3);
    assert!(kinds(&check("onto-via", &onto_via, "")).contains(&Kind::Short));
}

#[test]
fn sizes_are_checked_one_by_one() {
    let thin = wide_track(1, (0.0, 0.0), (10.0, 0.0), 0.1);
    assert_eq!(kinds(&check("thin", &thin, "")), [Kind::TrackWidth]);
    let ring = via(1, (0.0, 0.0), 0.45, 0.3);
    assert_eq!(kinds(&check("ring", &ring, "")), [Kind::AnnularWidth]);
    let hole = via(1, (0.0, 0.0), 0.6, 0.15);
    assert_eq!(kinds(&check("hole", &hole, "")), [Kind::HoleSize]);
    let holes = via(1, (0.0, 0.0), 0.6, 0.3) + &via(1, (0.5, 0.0), 0.6, 0.3);
    assert_eq!(kinds(&check("holes", &holes, "")), [Kind::HoleToHole]);
}

#[test]
fn the_edge_must_close_and_keep_its_distance() {
    let edge = drawn("Edge.Cuts", "gr_rect (start -5 -5) (end 15 5)");
    let near = edge.clone() + &track(1, (0.0, 4.6), (10.0, 4.6));
    assert_eq!(kinds(&check("edge", &near, "")), [Kind::EdgeClearance]);
    let open =
        drawn("Edge.Cuts", "gr_line (start 0 0) (end 10 0)") + &drawn("Edge.Cuts", "gr_line (start 10 0) (end 10 9)");
    assert!(kinds(&check("open", &open, "")).contains(&Kind::InvalidOutline));
}

#[test]
fn necks_and_slivers_show_in_the_copper_of_a_net() {
    // Two squares with a bridge 0.1 mm wide, and with one 0.5 mm wide.
    let squares = |half: f64| {
        let left = [
            (4.0, half),
            (4.0, 4.0),
            (0.0, 4.0),
            (0.0, -4.0),
            (4.0, -4.0),
            (4.0, -half),
        ];
        let right = [
            (5.0, -half),
            (5.0, -4.0),
            (9.0, -4.0),
            (9.0, 4.0),
            (5.0, 4.0),
            (5.0, half),
        ];
        let ring: Vec<_> = left.into_iter().chain(right).collect();
        zone(1, &ring) + &part_in_zone()
    };
    let found = check("neck", &squares(0.05), "");
    assert_eq!(kinds(&found), [Kind::ConnectionWidth]);
    assert_eq!(found[0].found, Some(mm(0.1)));
    assert_eq!(kinds(&check("no-neck", &squares(0.25), "")), []);

    let pointed = [(0.0, 0.0), (0.0, 4.0), (4.0, 4.0), (4.0, 1.0), (9.0, 0.5), (4.0, 0.0)];
    assert_eq!(
        kinds(&check("sliver", &(zone(1, &pointed) + &part_in_zone()), "")),
        [Kind::CopperSliver]
    );
}

/// A pad for copper to be joined to, as a zone without one is isolated.
fn part_in_zone() -> String {
    format!("(footprint \"X\" (layer \"F.Cu\") (at 2 2) {})", pad(1))
}

#[test]
fn copper_that_joins_nothing_is_isolated() {
    let square = zone(1, &[(0.0, 0.0), (9.0, 0.0), (9.0, 9.0), (0.0, 9.0)]);
    assert_eq!(kinds(&check("isolated", &square, "")), [Kind::IsolatedCopper]);
}

#[test]
fn pairs_keep_their_gap_and_stay_together() {
    let rules = "(rule pairs (condition \"A.inDiffPair('*')\") (constraint diff_pair_gap (min 0.2mm) (max 0.3mm))
        (constraint diff_pair_uncoupled (max 2mm)))";
    let pair = track(3, (0.0, 0.0), (10.0, 0.0)) + &track(4, (0.0, 0.45), (10.0, 0.45));
    assert_eq!(kinds(&check("pair", &pair, rules)), []);
    let apart = pair + &track(3, (11.0, 0.0), (16.0, 0.0)) + &track(4, (11.0, 1.0), (16.0, 1.0));
    let found = check("apart", &apart, rules);
    assert_eq!(kinds(&found), [Kind::PairGap, Kind::PairUncoupled]);
    assert_eq!((found[0].found, found[1].found), (Some(mm(0.8)), Some(mm(5.0))));
}

#[test]
fn lengths_are_compared_with_limits_and_with_each_other() {
    let nets = track(1, (0.0, 0.0), (10.0, 0.0)) + &track(2, (0.0, 5.0), (14.0, 5.0));
    let long = check("long", &nets, "(rule long (constraint length (max 12mm)))");
    assert_eq!(kinds(&long), [Kind::Length]);
    assert_eq!(long[0].found, Some(mm(14.0)));
    let skew = check("skew", &nets, "(rule skew (constraint skew (max 3mm)))");
    assert_eq!(kinds(&skew), [Kind::Skew]);
    assert_eq!(skew[0].found, Some(mm(4.0)));
    let vias = nets + &via(1, (0.0, 0.0), 0.8, 0.3);
    let vias = check("vias", &vias, "(rule vias (constraint via_count (max 0)))");
    assert_eq!(kinds(&vias), [Kind::ViaCount]);
}

#[test]
fn physical_clearance_holds_within_a_net_too() {
    let body = track(1, (0.0, 0.0), (10.0, 0.0)) + &track(1, (0.0, 0.5), (10.0, 0.5));
    let found = check(
        "physical",
        &body,
        "(rule apart (constraint physical_clearance (min 1mm)))",
    );
    assert_eq!(kinds(&found), [Kind::Clearance]);
    assert_eq!((found[0].found, found[0].reason), (Some(mm(0.3)), Reason::Rule(0)));
}

#[test]
fn courtyards_and_rule_areas_are_for_whole_parts() {
    let part = |x: f64| {
        let courtyard =
            "(fp_rect (start -1 -1) (end 1 1) (stroke (width 0.05) (type solid)) (fill no) (layer \"F.CrtYd\"))";
        format!("(footprint \"X\" (layer \"F.Cu\") (at {x} 0) {courtyard} {})", pad(0))
    };
    assert_eq!(
        kinds(&check("courtyards", &(part(0.0) + &part(1.5)), "")),
        [Kind::CourtyardsOverlap]
    );
    assert_eq!(kinds(&check("beside", &(part(0.0) + &part(2.5)), "")), []);

    let area = "(zone (net 0) (net_name \"\") (layer \"F.Cu\") (hatch edge 0.5) (keepout (tracks not_allowed) (vias allowed)
        (pads allowed) (copperpour allowed) (footprints allowed)) (polygon (pts (xy 4 -1) (xy 6 -1) (xy 6 1) (xy 4 1))))\n";
    let found = check("area", &(track(1, (0.0, 0.0), (10.0, 0.0)) + area), "");
    assert_eq!(kinds(&found), [Kind::NotAllowed]);
}

#[test]
fn the_project_says_how_bad_a_finding_is() {
    let body = track(1, (0.0, 0.0), (10.0, 0.0)) + &track(2, (0.0, 0.25), (10.0, 0.25));
    let severity = |name: &str, severities: &str, exclusions: &str, rules: &str| {
        let (board, settings) = Files::new(name, &body, rules, severities, exclusions).load();
        let found = full(&board, &settings).findings();
        found.first().map(|f| f.severity)
    };
    assert_eq!(severity("usual", "{}", "[]", ""), Some(Severity::Error));
    assert_eq!(
        severity("warning", r#"{"clearance": "warning"}"#, "[]", ""),
        Some(Severity::Warning)
    );
    assert_eq!(severity("ignore", r#"{"clearance": "ignore"}"#, "[]", ""), None);
    let accepted = r#"["clearance|0|0|0a-2-0-0.25|0a-1-0-0"]"#;
    assert_eq!(severity("accepted", "{}", accepted, ""), Some(Severity::Excluded));
    let rule = "(rule mild (severity warning) (constraint clearance (min 0.3mm)))";
    assert_eq!(severity("rule", "{}", "[]", rule), Some(Severity::Warning));
}

/// Forty tracks beside each other, each too near the next.
fn comb() -> (Board, DesignSettings) {
    let tracks: String = (0..40)
        .map(|n| (n % 2 + 1, n as f64 * 0.35))
        .map(|(net, y)| track(net, (0.0, y), (10.0, y)))
        .collect();
    Files::new("comb", &tracks, "", "{}", "[]").load()
}

#[test]
fn a_run_shows_how_far_it_is_and_can_be_stopped() {
    let (board, settings) = comb();
    let rules = || Rules::new(&board, &settings, no_text);
    let progress = Progress::default();
    assert_eq!(progress.fraction(), 0.0);
    let mut checked = Checked::new(rules(), &progress).unwrap();
    assert_eq!((progress.fraction(), checked.findings().len()), (1.0, 39));

    progress.stop();
    assert!(Checked::new(rules(), &progress).is_none());
    let mut fewer = board.clone();
    Arc::make_mut(&mut fewer.tracks).remove(3);
    assert!(!checked.update(&fewer, &progress));
    assert_eq!(checked.findings(), full(&board, &settings).findings());
    assert!(checked.update(&fewer, &Progress::default()));
    assert_eq!(checked.findings(), full(&fewer, &settings).findings());
}

#[test]
fn after_an_edit_findings_are_those_of_a_full_check() {
    let (mut board, settings) = comb();
    let mut checked = full(&board, &settings);
    let mut edit = |change: &dyn Fn(&mut Vec<ecad_model::Track>), count: usize| {
        change(Arc::make_mut(&mut board.tracks));
        assert!(checked.update(&board, &Progress::default()));
        let found = checked.findings();
        assert_eq!(found.len(), count);
        assert_eq!(found, full(&board, &settings).findings());
    };
    // Each has two neighbours. Those after it in the list get other numbers.
    edit(&|tracks| _ = tracks.remove(10), 37);
    let far = Point::mm(0.0, 100.0);
    let place = |tracks: &mut Vec<ecad_model::Track>, n: usize, by: Point| {
        if let TrackShape::Line { start, end } = &mut tracks[n].shape {
            (*start, *end) = (*start + by, *end + by);
        }
    };
    edit(&|tracks| place(tracks, 20, far), 35);
    edit(&|tracks| place(tracks, 20, Point::ZERO - far), 37);
    // Its twin has lost one neighbour already.
    edit(&|tracks| tracks.insert(0, tracks[10]), 38);
}
