//! - `accepting`: accepting findings, and how bad each kind is
//! - `accepting_sheets`: the same on the schematic
//! - `choosing`: going to a finding, and marks
//! - `counting`: the findings of the window against those of the engine
//! - `following`: the checks after an edit

mod accepting;
mod accepting_sheets;
mod choosing;
mod counting;
mod following;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use ecad_check::{drc, erc, parity};
use ecad_model::{Severity, mm};
use ecad_rules::Rules;
use gpui::{Entity, TestAppContext, VisualTestContext, px, size};

use super::{
    Set, State,
    finding::{Amount, Findings, Kind, Place},
    strokes_of,
};
use crate::{
    board_setup::SetupPage,
    design::{Design, open::open_design},
    drawings::DrawingId,
    layout::TableTab,
    panels::tables::found::{Show, is_heading},
    workspace::{Selection, View, Workspace, tests::open},
};

const PROJECT: &str = r#"{"board": {"design_settings": {"rules": {"min_clearance": 0.0},
    "rule_severities": {"track_dangling": "ignore"}, "drc_exclusions": ["clearance|0|0|ok-b|ok-a"]}},
    "net_settings": {"classes": [{"name": "Default", "clearance": 0.2, "track_width": 0.2}]}}"#;

const SHEET: &str = r##"(kicad_sch (version 20250114) (generator "eeschema") (uuid "top") (paper "A4") (lib_symbols
    (symbol "R" (property "Reference" "R") (symbol "R_1_1"
        (pin passive line (at -2.54 0 0) (length 1.27) (name "~") (number "1"))
        (pin passive line (at 2.54 0 180) (length 1.27) (name "~") (number "2")))))
    (symbol (lib_id "R") (at 50.8 50.8 0) (unit 1) (on_board yes) (uuid "r1")
        (property "Reference" "R1" (at 0 0 0)) (property "Value" "10k" (at 0 0 0))
        (pin "1" (uuid "11111111-0000-4000-8000-000000000000")) (pin "2" (uuid "22222222-0000-4000-8000-000000000000"))
        (instances (project "faulty" (path "/top" (reference "R1") (unit 1))))))"##;

fn track(net: u32, name: &str, from: (f64, f64), to: (f64, f64)) -> String {
    let ((a, b), (c, d)) = (from, to);
    format!("(segment (start {a} {b}) (end {c} {d}) (width 0.2) (layer \"F.Cu\") (net {net}) (uuid \"{name}\"))\n")
}

fn faulty(name: &str, with_sheet: bool) -> Design {
    let file = faulty_file(name, with_sheet);
    let design = opened(&file);
    std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
    design
}

/// Two tracks 0.1 mm apart where 0.2 are asked for, two more of which the project accepts it, two that cross, a part
/// that is only on the board and one that is only on the sheet.
fn faulty_file(name: &str, with_sheet: bool) -> PathBuf {
    let body = [
        track(1, "a", (0., 0.), (10., 0.)),
        track(2, "b", (0., 0.3), (10., 0.3)),
        track(1, "ok-a", (0., 5.), (10., 5.)),
        track(2, "ok-b", (0., 5.25), (10., 5.25)),
        track(3, "c", (20., -2.), (20., 2.)),
        track(4, "d", (18., 0.), (22., 0.)),
    ]
    .concat();
    let board = format!(
        r#"(kicad_pcb (version 20241229) (generator "test") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (net 0 "") (net 1 "A") (net 2 "B") (net 3 "C") (net 4 "D")
        (gr_rect (start -20 -20) (end 60 60) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
        (footprint "X" (layer "F.Cu") (at 40 40) (property "Reference" "R9" (at 0 0) (layer "F.SilkS"))
            (pad "1" smd circle (at 0 0) (size 1 1) (layers "F.Cu")))
        {body})"#
    );
    let folder: PathBuf = std::env::temp_dir().join(format!("ecad-checks-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = |end: &str| folder.join(format!("faulty.{end}"));
    std::fs::write(file("kicad_pcb"), board).unwrap();
    std::fs::write(file("kicad_pro"), PROJECT).unwrap();
    if with_sheet {
        std::fs::write(file("kicad_sch"), SHEET).unwrap();
    }
    file("kicad_pcb")
}

fn opened(file: &Path) -> Design {
    let mut design = open_design(file).unwrap();
    // Whether KiCad is on this computer must make no difference.
    design.demands = Arc::new(crate::design::demands::Demands {
        board_file: None,
        top_sheet: None,
        ..(*design.demands).clone()
    });
    design
}

fn shown<'a>(
    name: &str,
    with_sheet: bool,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let (view, cx) = open(faulty(name, with_sheet), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    cx.run_until_parked();
    (view, cx)
}

fn found(this: &Workspace, set: Set) -> Arc<Findings> {
    this.checks.of(set).findings.clone().expect("the checks have run")
}

fn kinds(findings: &Findings) -> Vec<Kind> {
    findings.kinds.iter().map(|k| k.kind).collect()
}

const CLOSE: Kind = Kind::Board(drc::Kind::Clearance);

#[gpui::test]
fn opening_a_design_checks_it(cx: &mut TestAppContext) {
    let (view, cx) = shown("opening", true, cx);
    view.update_in(cx, |this, window, cx| {
        let board = found(this, Set::Board);
        let listed = kinds(&board);
        for kind in [
            drc::Kind::Clearance,
            drc::Kind::TracksCrossing,
            drc::Kind::ExtraFootprint,
            drc::Kind::MissingFootprint,
        ] {
            assert!(listed.contains(&Kind::Board(kind)), "{kind:?} is not in {listed:?}");
        }
        // What is still to route is counted by the ratsnest alone, so that it shows once.
        assert!(!listed.contains(&Kind::Board(drc::Kind::Unconnected)));
        assert_eq!(board.accepted, 1);
        assert_eq!(board.errors + board.warnings + board.accepted, board.all.len());

        let close = board.all.iter().find(|f| f.kind == CLOSE && !f.is_accepted()).unwrap();
        assert_eq!(close.found, Some(Amount::Length(mm(0.1))));
        assert_eq!(close.figures(this.unit()), ["0.100 mm", "≥ 0.200 mm"]);
        assert_eq!(close.between, ["Track, A", "Track, B"]);
        assert!(
            close
                .rule
                .as_ref()
                .is_some_and(|(rule, page)| rule.contains("Default") && *page == Some(SetupPage::Classes)),
            "{:?}",
            close.rule
        );

        let sheet = found(this, Set::Schematic);
        assert_eq!(kinds(&sheet), [Kind::Schematic(erc::Kind::PinNotConnected)]);
        assert_eq!(sheet.errors, 2);
        this.run("drc", window, cx);
    });
    cx.run_until_parked();
    // The bar counts both.
    view.update(cx, |this, _| {
        let errors = found(this, Set::Board).errors + found(this, Set::Schematic).errors;
        assert_eq!(this.checks_status()[0].words, format!("{errors} errors"));
    });
}

#[gpui::test]
fn the_table_groups_filters_and_folds(cx: &mut TestAppContext) {
    let (view, cx) = shown("listing", true, cx);
    let listed = |this: &Workspace| {
        let all = found(this, Set::Board);
        let rows = this.tables.rows.iter().filter(|row| !is_heading(**row));
        rows.map(|row| all.all[*row as usize].clone()).collect::<Vec<_>>()
    };
    let headings = |this: &Workspace| this.tables.rows.iter().filter(|row| is_heading(**row)).count();
    view.update_in(cx, |this, window, cx| this.show_table(TableTab::Drc, window, cx));
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        let all = found(this, Set::Board);
        assert_eq!((listed(this).len(), headings(this)), (all.open(), all.kinds.len()));
        // Errors stand before warnings.
        let severities: Vec<_> = listed(this).iter().map(|f| f.severity).collect();
        assert!(severities.is_sorted_by(|a, b| a >= b), "{severities:?}");
        this.fold_kind(Set::Board, CLOSE, cx);
        assert_eq!((listed(this).len(), headings(this)), (all.open() - 1, all.kinds.len()));
        // Going to one that is folded away opens it.
        let at = all
            .all
            .iter()
            .position(|f| f.kind == CLOSE && !f.is_accepted())
            .unwrap();
        this.choose_finding(Set::Board, at, cx);
        assert_eq!(listed(this).len(), all.open());
        this.list_findings(Set::Board, Show::Accepted, window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        assert!(listed(this).len() == 1 && listed(this)[0].is_accepted());
        this.list_findings(Set::Board, Show::Errors, window, cx);
    });
    cx.run_until_parked();
    view.update(cx, |this, _| {
        assert_eq!(listed(this).len(), found(this, Set::Board).errors);
        this.filter_table("r9".to_owned());
        this.tables.show[0] = Show::All;
    });
    view.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    view.update(cx, |this, _| {
        assert!(!listed(this).is_empty() && listed(this).iter().all(|f| f.between_words().contains("R9")));
    });
}

#[gpui::test]
fn checks_that_are_stopped_say_nothing(cx: &mut TestAppContext) {
    let (view, cx) = open(faulty("stopping", true), cx);
    view.update_in(cx, |this, window, cx| {
        this.forget_checks(cx);
        assert!(matches!(this.checks.of(Set::Board).state, State::Never));
        assert_eq!(this.checks_status()[0].words, "No checks run");
        this.check_all(cx);
        assert!(this.is_available("stopchecks"));
        assert_eq!(this.checks_status()[0].words, "Checking");
        this.run("stopchecks", window, cx);
        assert_eq!(this.checks_status()[0].words, "Checks stopped");
        assert!(!this.is_available("stopchecks"));
    });
}

#[gpui::test]
fn another_design_never_gets_the_findings_of_the_last(cx: &mut TestAppContext) {
    let (view, cx) = open(faulty("another", true), cx);
    view.update(cx, |this, cx| {
        this.check_all(cx);
        this.set_design(faulty("other", false), None, cx);
    });
    cx.run_until_parked();
    view.update(cx, |this, _| {
        // Without a schematic there is nothing to compare with, and no schematic to check.
        let missing = Kind::Board(drc::Kind::MissingFootprint);
        assert!(!kinds(&found(this, Set::Board)).contains(&missing));
        assert!(this.checks.of(Set::Schematic).findings.is_none());
        assert!(!this.can_check(Set::Schematic) && !this.is_available("erc"));
        assert_eq!(this.checks_state(Set::Schematic).unwrap(), "No schematic to check.");
    });
}

#[gpui::test]
fn a_design_counts_as_free_of_errors_only_when_all_was_checked(cx: &mut TestAppContext) {
    let mut design = faulty("clean", false);
    let mut board = design.board.clone();
    board.tracks = Arc::default();
    board.footprints = Arc::default();
    let demands = design.demands.clone();
    design = Design::new(board, ecad_model::Schematic::default());
    let mut demands = (*demands).clone();
    design.demands = Arc::new(demands.clone());
    let (view, cx) = open(design, cx);
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        assert_eq!(
            this.checks_status()[0].words,
            "No errors",
            "{:?}",
            found(this, Set::Board).all
        );
        let mut board = this.design.board.clone();
        let checks = Arc::make_mut(board.check_settings.get_or_insert_default());
        let profiles = drc::Kind::TuningProfileTracks.key();
        checks.severities.insert(profiles.into(), Severity::Error);
        let mut design = Design::new(board, ecad_model::Schematic::default());
        demands.unread.push("Board: something was not read.".to_owned());
        let asked = demands.board.as_mut().unwrap();
        asked.tuning_profiles.push(ecad_model::TuningProfile {
            class: "Fast".into(),
            name: "Thin".into(),
            is_known: true,
            has_widths: true,
            layers: Vec::new(),
            via_delay: 0,
        });
        design.demands = Arc::new(demands);
        this.set_design(design, None, cx);
    });
    cx.run_until_parked();
    view.update(cx, |this, _| {
        let words: Vec<_> = this.checks_status().into_iter().map(|part| part.words).collect();
        assert_eq!(words, ["0 errors", "0 warnings", "Not all checked"]);
        let not_built = "Not checked yet: track doesn't match its tuning profile.";
        assert_eq!(
            this.not_checked(Set::Board),
            [not_built, "Board: something was not read."]
        );
    });
}

#[test]
fn a_change_of_plane_with_no_return_near_says_how_far_none_was_found() {
    let kind = drc::Kind::ReferenceChange;
    let wanted = Some(drc::Limit::AtMost(mm(5.08)));
    let found = super::board::found_amount(kind, None, wanted, Amount::Length);
    assert_eq!(found, Some(Amount::NoneWithin(mm(5.08) * drc::RETURN_LOOK)));
    let finding = super::finding::Finding {
        kind: Kind::Board(kind),
        severity: kind.usual_severity(),
        text: kind.title().to_owned(),
        between: vec![],
        items: vec![],
        symbols: vec![],
        nets: vec![],
        place: Place::Board {
            at: ecad_model::Point::ZERO,
            layer: None,
        },
        found,
        wanted: wanted.map(|limit| super::finding::Wanted::new(limit, Amount::Length)),
        rule: None,
        accepted: None,
        on_sheet: None,
    };
    assert_eq!(finding.figures(crate::settings::Unit::Mm), ["> 20.3 mm", "≤ 5.080 mm"]);
    assert_eq!(
        finding.figures(crate::settings::Unit::Mil),
        ["> 800 mil", "≤ 200.0 mil"]
    );
    let near = super::board::found_amount(kind, Some(mm(3.)), wanted, Amount::Length);
    assert_eq!(near, Some(Amount::Length(mm(3.))));
}
