use std::{path::PathBuf, sync::Arc};

use ecad_check::{drc, erc, parity};
use ecad_model::{Severity, mm};
use ecad_rules::Rules;
use gpui::{Entity, TestAppContext, VisualTestContext, px, size};

use super::{
    Set, State, board,
    finding::{Amount, Findings, Kind, Place},
};
use crate::{
    design::{Design, open::open_design},
    drawings::DrawingId,
    layout::TableTab,
    panels::tables::found::{Show, is_heading},
    workspace::{Selection, View, Workspace, tests::open},
};

const PROJECT: &str = r#"{"board": {"design_settings": {"rules": {"min_clearance": 0.0},
    "drc_exclusions": ["clearance|0|0|ok-b|ok-a"]}},
    "net_settings": {"classes": [{"name": "Default", "clearance": 0.2, "track_width": 0.2}]}}"#;

const SHEET: &str = r##"(kicad_sch (version 20250114) (generator "eeschema") (uuid "top") (paper "A4") (lib_symbols
    (symbol "R" (property "Reference" "R") (symbol "R_1_1"
        (pin passive line (at -2.54 0 0) (length 1.27) (name "~") (number "1"))
        (pin passive line (at 2.54 0 180) (length 1.27) (name "~") (number "2")))))
    (symbol (lib_id "R") (at 50.8 50.8 0) (unit 1) (on_board yes) (uuid "r1")
        (property "Reference" "R1" (at 0 0 0)) (property "Value" "10k" (at 0 0 0))
        (instances (project "faulty" (path "/top" (reference "R1") (unit 1))))))"##;

fn track(net: u32, name: &str, from: (f64, f64), to: (f64, f64)) -> String {
    let ((a, b), (c, d)) = (from, to);
    format!("(segment (start {a} {b}) (end {c} {d}) (width 0.2) (layer \"F.Cu\") (net {net}) (uuid \"{name}\"))\n")
}

/// Two tracks 0.1 mm apart where 0.2 are asked for, two more of which the project accepts it, two that cross, a part
/// that is only on the board and one that is only on the sheet.
fn faulty(name: &str, with_sheet: bool) -> Design {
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
    let mut design = open_design(&file("kicad_pcb")).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    // Whether KiCad is on this computer must make no difference.
    design.demands = Arc::new(crate::design::demands::Demands {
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
        // What is still to route is counted apart.
        assert!(!listed.contains(&Kind::Board(drc::Kind::Unconnected)));
        assert_eq!(board.accepted, 1);
        assert_eq!(board.errors + board.warnings + board.accepted, board.all.len());

        let close = board.all.iter().find(|f| f.kind == CLOSE && !f.is_accepted()).unwrap();
        assert_eq!(close.found, Some(Amount::Length(mm(0.1))));
        assert_eq!(close.figures(this.unit()), ["0.100 mm", "≥ 0.200 mm"]);
        assert_eq!(close.between, ["Track, A", "Track, B"]);
        assert!(
            close.rule.as_ref().is_some_and(|rule| rule.contains("Default")),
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
        assert_eq!(this.checks_status()[0].2, format!("{errors} errors"));
    });
}

/// Each fault shows once: loose ends as work to route, and everything else as a finding.
#[gpui::test]
fn the_window_and_the_engine_count_the_same(cx: &mut TestAppContext) {
    let (view, cx) = shown("counting", true, cx);
    view.update(cx, |this, _| compare_with_engine(this, "faulty"));
}

fn compare_with_engine(this: &Workspace, name: &str) {
    let design = &this.design;
    let settings = design.demands.board.as_ref().unwrap();
    let rules = Rules::new(&design.board, settings, board::draw);
    let engine = drc::Checked::new(rules, &drc::Progress::default()).unwrap().findings();
    let to_route = engine.iter().filter(|f| f.kind == drc::Kind::Unconnected).count();
    let differences = parity::compare(
        &design.schematic,
        &design.nets,
        &design.board,
        parity::Match::References,
    );
    let severity = |kind: &drc::Kind| {
        let own = settings.severities.get(kind.key()).copied();
        own.unwrap_or(kind.usual_severity())
    };
    let kind = |d: &parity::Difference| drc::Kind::ALL.iter().find(|k| Some(k.key()) == d.change.key()).copied();
    let differ = differences
        .iter()
        .filter_map(kind)
        .filter(|k| severity(k) != Severity::Ignore)
        .count();
    let differ = if design.schematic.instances.is_empty() {
        0
    } else {
        differ
    };
    let window = found(this, Set::Board);
    assert_eq!(window.all.len(), engine.len() - to_route + differ, "{name}");
    let missing = this.connections.as_ref().unwrap().missing;
    // One finding for each pair of islands that is not joined, as the ratsnest has one line.
    println!("{name}: {to_route} findings of things that are not joined, {missing} lines to route");
    let sheet = this.checks.of(Set::Schematic).findings.clone().unwrap_or_default();
    println!(
        "{name}: engine {} on the board and {differ} differences; window {} errors, {} warnings, {} accepted; \
         schematic {} errors, {} warnings, {} accepted",
        engine.len(),
        window.errors,
        window.warnings,
        window.accepted,
        sheet.errors,
        sheet.warnings,
        sheet.accepted,
    );
}

#[gpui::test]
fn choosing_a_finding_goes_there_and_lights_it(cx: &mut TestAppContext) {
    let (view, cx) = shown("choosing", true, cx);
    view.update_in(cx, |this, window, cx| {
        this.select(Selection::Vias(vec![]), false, cx);
        this.set_view(View::Schematic, cx);
        this.show_table(TableTab::Drc, window, cx);
        let all = found(this, Set::Board);
        let at = all
            .all
            .iter()
            .position(|f| f.kind == CLOSE && !f.is_accepted())
            .unwrap();
        this.choose_finding(Set::Board, at, cx);
    });
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        assert_eq!((this.view, &this.selection), (View::Board, &Selection::Nothing));
        let mut lit = this.selected_items().to_vec();
        lit.sort_by_key(|item| format!("{item:?}"));
        assert_eq!(lit, [ecad_render::Item::Track(0), ecad_render::Item::Track(1)]);
        // From edge to edge: the tracks are 0.2 mm wide and 0.3 mm apart.
        let gap = this.chosen_finding().unwrap().0.gap.expect("it has been measured");
        assert_eq!([gap.from.y, gap.to.y].map(|y| y.min(y)), [mm(0.1), mm(0.2)]);
        assert_eq!(gap.from.x, gap.to.x);
        assert_eq!(this.chosen_marks(DrawingId::Board).len(), 2);
        assert!(this.chosen_marks(DrawingId::Sheet).is_empty());
        assert_eq!(this.place_in_kind(), Some((1, 1)));
        // Selecting something leaves it.
        this.select(Selection::Tracks(vec![2]), false, cx);
        assert!(this.chosen_finding().is_none());
    });
}

#[gpui::test]
fn a_finding_on_a_sheet_opens_the_schematic(cx: &mut TestAppContext) {
    let (view, cx) = shown("sheet", true, cx);
    view.update(cx, |this, cx| {
        this.set_view(View::Board, cx);
        this.choose_finding(Set::Schematic, 0, cx);
        assert_eq!(this.view, View::Split);
        assert_eq!(this.chosen_symbols().len(), 1);
        assert_eq!(this.chosen_marks(DrawingId::Sheet).len(), 1);
        // A part with no footprint can only be shown on its sheet.
        let all = found(this, Set::Board);
        let missing = Kind::Board(drc::Kind::MissingFootprint);
        let at = all.all.iter().position(|f| f.kind == missing).unwrap();
        assert!(matches!(all.all[at].place, Place::Sheet { sheet: 0, .. }));
        this.choose_finding(Set::Board, at, cx);
        assert_eq!(this.chosen_marks(DrawingId::Sheet).len(), 1);
    });
}

#[gpui::test]
fn next_and_previous_go_round(cx: &mut TestAppContext) {
    let (view, cx) = shown("stepping", true, cx);
    cx.simulate_keystrokes("f8");
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        let count = found(this, Set::Board).open();
        let at = |this: &Workspace| this.chosen_finding().map(|(chosen, _)| (chosen.set, chosen.at));
        let first = at(this);
        assert!(first.is_some_and(|(set, _)| set == Set::Board));
        let mut seen = vec![first];
        for _ in 1..count {
            this.run("nextfound", window, cx);
            assert!(!seen.contains(&at(this)), "each comes once");
            seen.push(at(this));
        }
        this.run("nextfound", window, cx);
        assert_eq!(at(this), first);
        this.run("prevfound", window, cx);
        assert_eq!(at(this), seen[count - 1]);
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
        assert_eq!(this.checks_status()[0].2, "No checks run");
        this.check_all(cx);
        assert!(this.is_available("stopchecks"));
        assert_eq!(this.checks_status()[0].2, "Checking");
        this.run("stopchecks", window, cx);
        assert_eq!(this.checks_status()[0].2, "Checks stopped");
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
        assert_eq!(
            this.checks_state(Set::Schematic).unwrap(),
            "There is no schematic to check."
        );
    });
}

#[gpui::test]
fn an_edit_makes_the_findings_old_until_they_are_checked_again(cx: &mut TestAppContext) {
    let (view, cx) = shown("editing", true, cx);
    view.update_in(cx, |this, window, cx| {
        let before = found(this, Set::Board);
        let at = before
            .all
            .iter()
            .position(|f| f.kind == CLOSE && !f.is_accepted())
            .unwrap();
        this.choose_finding(Set::Board, at, cx);
        assert!(!this.is_out_of_date(Set::Board));
        // The two tracks that cross go.
        let mut board = this.design.board.clone();
        Arc::make_mut(&mut board.tracks).truncate(4);
        let mut design = Design::new(board, this.design.schematic.clone());
        design.demands = this.design.demands.clone();
        this.design = Arc::new(design);
        assert!(this.is_out_of_date(Set::Board));
        assert!(this.checks_status().iter().any(|part| part.2 == "Out of date"));
        assert!(
            this.selected_items().is_empty(),
            "what it was about may be something else now"
        );
        this.run("drc", window, cx);
    });
    cx.run_until_parked();
    view.update(cx, |this, _| {
        assert!(!this.is_out_of_date(Set::Board));
        let all = found(this, Set::Board);
        assert!(!kinds(&all).contains(&Kind::Board(drc::Kind::TracksCrossing)));
        // The finding that is looked at stays.
        let (chosen, finding) = this.chosen_finding().expect("it is still wrong");
        assert_eq!((finding.kind, chosen.at < all.all.len()), (CLOSE, true));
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
    // KiCad has more checks than this program, so only a project that does not want those is ever free of errors.
    let mut demands = (*demands).clone();
    let wanted = demands.board.as_mut().unwrap();
    let unwanted = drc::Kind::NOT_BUILT
        .iter()
        .map(|kind| (kind.key().into(), Severity::Ignore));
    wanted.severities.extend(unwanted);
    design.demands = Arc::new(demands.clone());
    let (view, cx) = open(design, cx);
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        assert_eq!(
            this.checks_status()[0].2,
            "No errors",
            "{:?}",
            found(this, Set::Board).all
        );
        let mut design = Design::new(this.design.board.clone(), ecad_model::Schematic::default());
        demands.unread.push("Board: something was not read.".to_owned());
        design.demands = Arc::new(demands);
        this.set_design(design, None, cx);
    });
    cx.run_until_parked();
    view.update(cx, |this, _| {
        let words: Vec<_> = this.checks_status().into_iter().map(|part| part.2).collect();
        assert_eq!(words, ["0 errors", "0 warnings", "Not all checked"]);
        assert_eq!(this.not_checked(Set::Board), ["Board: something was not read."]);
    });
}

#[gpui::test]
fn marks_can_be_hidden(cx: &mut TestAppContext) {
    let (view, cx) = shown("marks", true, cx);
    view.update(cx, |this, cx| {
        let all = found(this, Set::Board);
        let on_board = |f: &&super::finding::Finding| matches!(f.place, Place::Board { .. });
        let errors = all
            .all
            .iter()
            .filter(on_board)
            .filter(|f| f.severity == Severity::Error);
        assert_eq!(this.flags_on(DrawingId::Board).errors.len(), errors.count());
        // Two loose pins and a part without a footprint.
        let sheet = this.flags_on(DrawingId::Sheet);
        assert_eq!((sheet.errors.len(), sheet.warnings.len()), (2, 1));
        this.show_extra("marks", cx);
        assert!(this.flags_on(DrawingId::Board).is_empty() && this.flags_on(DrawingId::Sheet).is_empty());
    });
}

/// The counts of the window against those of the engine, which is itself compared with KiCad in its own tests.
#[gpui::test]
#[ignore = "needs the corpus, run with --release --nocapture"]
fn real_boards_have_as_many_findings_as_the_engine_says(cx: &mut TestAppContext) {
    let home = std::env::var("HOME").unwrap_or_default();
    let corpus = std::env::var("ECAD_CORPUS").unwrap_or(format!("{home}/.cache/ecad-corpus"));
    let (view, cx) = open(faulty("corpus", false), cx);
    for name in [
        "royalblue54L_feather/RoyalBlue54L-Feather",
        "video/video",
        "vme-wren/vme-wren",
        "jetson-agx-thor-baseboard/jetson-agx-thor-baseboard",
    ] {
        let file = PathBuf::from(format!("{corpus}/kicad/demos/{name}.kicad_pro"));
        let design = open_design(&file).unwrap();
        view.update(cx, |this, cx| this.set_design(design, None, cx));
        let begun = std::time::Instant::now();
        cx.run_until_parked();
        println!("{name}: found after {:.1?}", begun.elapsed());
        view.update(cx, |this, _| {
            compare_with_engine(this, name);
            let settings = this.design.demands.schematic.as_ref().unwrap();
            let (libraries, _) = super::schematic::libraries(&this.design);
            let engine = erc::check(&this.design.schematic, &this.design.nets, settings, libraries.as_ref());
            assert_eq!(found(this, Set::Schematic).all.len(), engine.len(), "{name}");
            println!(
                "  not checked: {:?} {:?}",
                this.not_checked(Set::Board),
                this.not_checked(Set::Schematic)
            );
        });
    }
}
