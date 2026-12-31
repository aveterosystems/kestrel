//! The probe in the window, on a divider of 10 V over 1k and 3k drawn once and used twice, as `A` with 10 V and as `B`
//! with 20 V.

use std::path::PathBuf;

use ecad_nets::{Item, Page};
use gpui::{Entity, TestAppContext, VisualTestContext};

use super::probe::PROBE;
use crate::{
    design::open::open_design,
    workspace::{Workspace, tests::open},
};

#[path = "../../../spice/tests/common/sheet.rs"]
mod sheet;

use sheet::{Part, write_used_twice};

fn part<'a>(reference: &'a str, value: &'a str, nets: [&'a str; 2]) -> Part<'a> {
    Part {
        reference,
        value,
        nets,
        fields: &[],
    }
}

/// The project opened, and its folder, which the test takes away.
fn used_twice<'a>(name: &str, cx: &'a mut TestAppContext) -> (PathBuf, Entity<Workspace>, &'a mut VisualTestContext) {
    let sources = [part("V1", "10", ["a", "0"]), part("V2", "20", ["b", "0"])];
    let inner = [
        (part("R1", "1k", ["in", "out"]), ["R1", "R11"]),
        (part("R2", "3k", ["out", "0"]), ["R2", "R12"]),
    ];
    let path = write_used_twice(name, &sources, &inner);
    let (view, cx) = open(open_design(&path).unwrap(), cx);
    view.update_in(cx, |this, window, cx| {
        this.circuit_follows_project();
        this.run(PROBE, window, cx);
        assert!(this.probes() && this.circuit_shown());
    });
    cx.run_until_parked();
    (path.parent().unwrap().to_owned(), view, cx)
}

/// The use of a sheet and a pin of the part called this.
fn pin(this: &Workspace, reference: &str, number: &str) -> (usize, Item) {
    let (sheet, item) = this.pins_called(reference, number)[0];
    (sheet as usize, item)
}

/// The label of this name in a use of a sheet.
fn label(this: &Workspace, sheet: usize, name: &str) -> (usize, Item) {
    let page = Page::new(&this.design.schematic, sheet).unwrap();
    let at = page.sheet().labels.iter().position(|l| &*l.text == name).unwrap();
    (sheet, Item::Label(at as u32))
}

fn said(this: &Workspace) -> String {
    this.toast.as_ref().map_or(String::new(), |t| t.text.to_string())
}

#[gpui::test]
fn a_click_plots_and_a_second_one_takes_it_out(cx: &mut TestAppContext) {
    let (folder, view, cx) = used_twice("app-probed", cx);
    view.update(cx, |this, cx| {
        let clicked = |this: &mut Workspace, (sheet, item): (usize, Item), cx: &mut gpui::Context<Workspace>| {
            this.probe_item(sheet, item, cx);
            this.circuit.plotted[3].clone()
        };
        // The same label in the same file, by the use of the sheet that is open.
        let [a, b] = ["R1", "R11"].map(|r| pin(this, r, "1").0);
        assert_eq!(clicked(this, label(this, a, "out"), cx), ["V(/A/out)"]);
        assert_eq!(said(this), "V(/A/out) will be plotted on the next run.");
        assert_eq!(clicked(this, label(this, b, "out"), cx), ["V(/A/out)", "V(/B/out)"]);
        // Either pin of a part with two has its one current.
        assert_eq!(clicked(this, pin(this, "R12", "1"), cx)[2], "I(R12)");
        let kept = std::fs::read_to_string(folder.join("app-probed.wbk")).unwrap();
        assert!(kept.contains("V(/B/out)") && kept.contains("I(R12)"), "{kept}");

        assert_eq!(clicked(this, pin(this, "R12", "2"), cx), ["V(/A/out)", "V(/B/out)"]);
        assert!(
            !this.switch_signal(3, "V(/a/OUT)", cx),
            "the list and the probe switch the same"
        );
        assert_eq!(this.circuit.plotted[3], ["V(/B/out)"]);
    });
    let _ = std::fs::remove_dir_all(folder);
}

#[gpui::test]
fn what_cant_be_plotted_says_why(cx: &mut TestAppContext) {
    let (folder, view, cx) = used_twice("app-refused", cx);
    view.update(cx, |this, cx| {
        let ground = label(this, 0, "0");
        this.probe_item(ground.0, ground.1, cx);
        assert_eq!(said(this), "Ground is 0 V. Every voltage is measured from it.");
        assert_eq!(this.probe_note(ground.1).unwrap().name, said(this));
        this.probe_item(0, Item::Symbol(0), cx);
        assert_eq!(said(this), "Click a pin for its current, or a wire for its voltage.");
        let source = pin(this, "V1", "1");
        for (analysis, why) in [(0, "An operating point has no plot."), (4, "Noise plots only noise")] {
            this.circuit.chosen = analysis;
            this.probe_item(source.0, source.1, cx);
            assert!(said(this).starts_with(why), "{}", said(this));
        }
        assert!(this.circuit.plotted.iter().all(Vec::is_empty));
    });
    let _ = std::fs::remove_dir_all(folder);
}

#[gpui::test]
fn the_probe_goes_with_a_second_press_and_with_the_circuit(cx: &mut TestAppContext) {
    let (folder, view, cx) = used_twice("app-put-away", cx);
    view.update_in(cx, |this, window, cx| {
        this.run(PROBE, window, cx);
        assert!(!this.probes());
        this.run(PROBE, window, cx);
        assert!(this.probes());
        this.show_circuit(false, cx);
        assert!(!this.probes());
    });
    let _ = std::fs::remove_dir_all(folder);
}

#[gpui::test]
#[ignore = "needs ngspice"]
fn what_is_probed_before_a_run_is_plotted_and_marked_after_it(cx: &mut TestAppContext) {
    let (folder, view, cx) = used_twice("app-run", cx);
    // ngspice runs beside the test's own clock.
    cx.executor().allow_parking();
    view.update(cx, |this, cx| {
        for (sheet, item) in [label(this, pin(this, "R11", "1").0, "out"), pin(this, "R12", "1")] {
            this.probe_item(sheet, item, cx);
        }
        this.run_circuit(cx);
    });
    cx.run_until_parked();
    view.update(cx, |this, _| {
        assert_eq!(this.circuit.failed, None);
        let ran = this.ran_as_chosen().unwrap();
        let plots = this.circuit_plots(&ran);
        let last = |n: usize| *plots[n].traces[0].values.last().unwrap();
        // 20 V over 1k and 3k.
        assert!((last(0) - 15.0).abs() < 1e-6 && (last(1) - 5e-3).abs() < 1e-9);
        let marked = this.plotted_on_sheets();
        assert_eq!(marked.nets.keys().map(|n| &**n).collect::<Vec<_>>(), ["/B/out"]);
        let (sheet, item) = pin(this, "R12", "1");
        assert_eq!(
            marked.pins.keys().copied().collect::<Vec<_>>(),
            [(sheet as u32, item)],
            "the pin it is positive into"
        );
        assert_ne!(marked.nets["/B/out"], marked.pins[&(sheet as u32, item)]);
        assert!(this.is_up_to_date(&ran));
        this.edition += 1;
        assert!(!this.is_up_to_date(&ran), "opened again");
        this.circuit.shown = false;
        assert_eq!(this.plotted_on_sheets().nets.is_empty(), this.design.has_board);
    });
    let _ = std::fs::remove_dir_all(folder);
}
