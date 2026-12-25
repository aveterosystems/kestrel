use ecad_edit::{Command, Item};
use ecad_model::Severity;

use super::{super::warnings::Lead, *};
use crate::{checks::Set, panels::tables::found::Show};

/// Two tracks that cross, two pads of a net that are not joined, an empty copper area and a barcode.
const FAULTY: &str = r#"(kicad_pcb (version 20241229) (generator "test") (general (thickness 1.6))
    (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (1 "F.Mask" user) (25 "Edge.Cuts" user))
    (net 0 "") (net 1 "A") (net 2 "B") (net 3 "C")
    (gr_rect (start -20 -20) (end 60 60) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
    (footprint "X" (layer "F.Cu") (at 40 40) (property "Reference" "R9" (at 0 0) (layer "F.SilkS"))
        (pad "1" smd circle (at 0 0) (size 1 1) (layers "F.Cu") (net 3 "C"))
        (pad "2" smd circle (at 5 0) (size 1 1) (layers "F.Cu") (net 3 "C")))
    (segment (start 20 -2) (end 20 2) (width 0.2) (layer "F.Cu") (net 1) (uuid "a"))
    (segment (start 18 0) (end 22 0) (width 0.2) (layer "F.Cu") (net 2) (uuid "b"))
    (barcode (at 1 1) (layer "F.SilkS") (size 5 5) (text "x"))
    (zone (net 1) (net_name "A") (layer "B.Cu") (uuid "z") (hatch edge 0.5) (connect_pads (clearance 0.2))
        (min_thickness 0.2) (polygon (pts (xy 0 0) (xy 10 0) (xy 10 10) (xy 0 10)))))"#;

fn leads(this: &Workspace) -> Vec<Lead> {
    let warnings = this.export_warnings();
    warnings.iter().filter_map(|w| w.lead.map(|(_, lead)| lead)).collect()
}

#[gpui::test]
fn a_board_with_faults_says_so_and_can_still_be_exported(cx: &mut TestAppContext) {
    let here = Folder::new("faults");
    let (view, cx) = shown(here.design(FAULTY), cx);
    view.update(cx, |this, _| {
        let warnings = this.export_warnings();
        let words: Vec<_> = warnings.iter().map(|w| w.words.as_str()).collect();
        assert!(
            words[0].ends_with("Files made now will include them."),
            "the gravest first: {words:?}"
        );
        assert_eq!(warnings[0].severity, Severity::Error);
        assert!(words.contains(&"1 connection to route."), "{words:?}");
        assert!(
            words.contains(&"One copper area is not filled, and will be missing."),
            "{words:?}"
        );
        assert!(words.contains(&"1 thing will be missing or not exact."), "{words:?}");
    });
    click("Export files", cx);
    view.update(cx, |this, _| {
        assert!(written(this).is_some());
        let Stage::Done(outcome) = &this.export.stage else {
            unreachable!()
        };
        let said: Vec<_> = outcome.report.findings.iter().map(ToString::to_string).collect();
        assert!(said.iter().any(|f| f.contains("barcodes")), "{said:?}");
    });
}

#[gpui::test]
fn checks_that_find_errors_stop_the_files(cx: &mut TestAppContext) {
    let here = Folder::new("checked");
    let (view, cx) = shown(here.design(FAULTY), cx);
    view.update(cx, |this, _| this.settings.export.check_first = true);
    click("Export files", cx);
    cx.run_until_parked();
    view.update(cx, |this, _| {
        assert_eq!(written(this), None, "nothing is made");
        let note = this.export.note.clone().unwrap_or_default();
        assert!(note.starts_with("Nothing was made, as the checks found"), "{note}");
        let words = this.export_warnings()[0].words.clone();
        assert!(
            words.ends_with("Nothing will be made until they are put right."),
            "{words}"
        );
    });
    assert!(!here.at("fab").exists(), "no folder of files");
}

#[gpui::test]
fn the_buttons_lead_to_what_is_wrong(cx: &mut TestAppContext) {
    let here = Folder::new("leads");
    let (view, cx) = shown(here.design(FAULTY), cx);
    click("lead See what", cx);
    view.update(cx, |this, _| {
        assert!(this.export.lists_unread);
        assert_eq!(this.export.unread, ["barcodes (line 10 of the board's file)"]);
    });
    click("lead See checks", cx);
    assert!(cx.debug_bounds("export").is_none());
    view.update(cx, |this, _| {
        let findings = this.checks.of(Set::Board).findings.as_ref().unwrap();
        assert!(findings.errors > 0);
        assert_eq!(this.tables.show[Set::Board as usize], Show::Errors);
    });
    cx.simulate_keystrokes("f f");
    click("lead See nets", cx);
    assert!(cx.debug_bounds("export").is_none());
}

#[gpui::test]
fn a_change_warns_until_it_is_saved(cx: &mut TestAppContext) {
    let here = Folder::new("unsaved");
    let (view, cx) = shown(here.design(SMALL), cx);
    let before = view.update(cx, |this, cx| {
        let before = leads(this);
        assert!(!before.contains(&Lead::Save));
        this.settings.refill = false;
        let items = vec![Item::Track(0)];
        this.edit(&Command::Delete { items }, cx).unwrap();
        assert!(
            leads(this).contains(&Lead::Check),
            "the checks are older than the board"
        );
        before
    });
    cx.run_until_parked();
    view.update(cx, |this, _| {
        let words: Vec<_> = this.export_warnings().into_iter().map(|w| w.words).collect();
        let old = "Copper areas were not filled again since the board has changed.";
        assert!(words.iter().any(|w| w == old), "{words:?}");
    });
    click("lead Refill", cx);
    view.update(cx, |this, _| assert!(!leads(this).contains(&Lead::Refill)));
    click("lead Save", cx);
    view.update(cx, |this, _| {
        assert!(!leads(this).contains(&Lead::Save), "{before:?}");
        assert!(!this.has_changes());
    });
}
