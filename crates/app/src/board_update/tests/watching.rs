//! The schematic is changed while the board is open: by another program, or here.

use std::time::Duration;

use ecad_check::parity::{Change, Match, compare};
use ecad_edit::schematic::{Command, FieldSetting, Setting, SheetItem};
use ecad_model::Pad;
use gpui::{TestAppContext, VisualTestContext};

use super::{BOARD, PARTS, Project, click, is_shown, parts, sheet};
use crate::{
    design::join::drawn_pads,
    workspace::{Selection, View},
};

/// Long enough for the files to be seen changed, and to be still.
fn wait(cx: &mut VisualTestContext) {
    wait_for(4, cx);
}

fn wait_for(looks: usize, cx: &mut VisualTestContext) {
    for _ in 0..looks {
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn a_changed_schematic_is_read_again_and_an_update_offered(cx: &mut TestAppContext) {
    let project = Project::new(Some(BOARD));
    let (view, cx) = project.window(cx);
    wait(cx);
    // What differed at first is no news.
    assert!(!is_shown("update offer", cx));
    project.write("t.kicad_sch", &sheet(&[("R1", "10k"), ("R2", "22k"), ("R33", "33k")]));
    wait(cx);
    view.read_with(cx, |this, _| {
        assert_eq!(this.design.schematic.sheets[0].symbols.len(), 3);
        // Nothing is done to the board by itself.
        assert_eq!(parts(&this.design.board), [("R1", "1k"), ("R9", "9k")]);
        assert!(!this.shows_update() && this.editing.history().to_undo().is_none());
    });
    click("update offer", cx);
    assert!(is_shown("change R33", cx));
    assert!(!is_shown("update offer", cx));
    click("make changes", cx);
    view.read_with(cx, |this, _| {
        assert_eq!(
            parts(&this.design.board),
            [("R1", "10k"), ("R9", "9k"), ("R2", "22k"), ("R33", "33k")]
        );
    });
}

#[gpui::test]
fn what_was_done_on_the_board_can_still_be_undone(cx: &mut TestAppContext) {
    let project = Project::new(Some(BOARD));
    let (view, cx) = project.window(cx);
    cx.simulate_keystrokes("d u");
    cx.run_until_parked();
    click("make changes", cx);
    project.write("t.kicad_sch", &sheet(&[("R1", "47k"), ("R2", "22k")]));
    wait(cx);
    assert!(is_shown("update offer", cx));
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert_eq!(parts(&this.design.board), [("R1", "1k"), ("R9", "9k")])
    });
}

#[gpui::test]
fn a_damaged_schematic_is_said_once_and_the_last_one_stays(cx: &mut TestAppContext) {
    let project = Project::new(Some(BOARD));
    let (view, cx) = project.window(cx);
    project.write("t.kicad_sch", "(kicad_sch (version");
    // Two looks, and before the message goes again.
    wait_for(2, cx);
    view.update(cx, |this, _| {
        assert_eq!(this.design.schematic.sheets[0].symbols.len(), PARTS.len());
        let said = this
            .toast
            .take()
            .map(|toast| toast.text.to_string())
            .unwrap_or_default();
        assert!(
            said.starts_with("The schematic changed on disk but couldn't be reloaded."),
            "{said}"
        );
    });
    wait(cx);
    view.read_with(cx, |this, _| assert!(this.toast.is_none()));
    // It is read as soon as it is sound again.
    project.write("t.kicad_sch", &sheet(&[("R1", "10k")]));
    wait(cx);
    view.read_with(cx, |this, _| {
        assert_eq!(this.design.schematic.sheets[0].symbols.len(), 1)
    });
}

#[gpui::test]
fn without_a_board_the_whole_design_is_read_again(cx: &mut TestAppContext) {
    let project = Project::new(None);
    let (view, cx) = project.window(cx);
    project.write("t.kicad_sch", &sheet(&[("R1", "10k")]));
    wait(cx);
    view.read_with(cx, |this, _| {
        assert_eq!(this.design.schematic.sheets[0].symbols.len(), 1);
        assert!(this.file.is_some());
    });
    click("update offer", cx);
    click("make changes", cx);
    view.read_with(cx, |this, _| assert_eq!(parts(&this.design.board), [("R1", "10k")]));
}

#[gpui::test]
fn a_change_made_here_is_offered_and_saving_it_is_no_news(cx: &mut TestAppContext) {
    let project = Project::new(Some(BOARD));
    // Nothing differs at first.
    let end = BOARD.rfind("(footprint").unwrap();
    project.write("t.kicad_pcb", &(BOARD[..end].to_owned() + ")"));
    project.write("t.kicad_sch", &sheet(&[("R1", "1k")]));
    let (view, cx) = project.window(cx);
    let set = |to: &str| Command::Set {
        items: vec![SheetItem {
            sheet: 0,
            item: ecad_nets::Item::Symbol(0),
        }],
        to: Setting::Field {
            name: "Value".into(),
            to: FieldSetting::Value(to.into()),
        },
    };
    view.update(cx, |this, cx| this.draft(&set("4k7"), cx));
    cx.run_until_parked();
    assert!(is_shown("update offer", cx));
    view.update(cx, |this, cx| this.draft(&set("1k"), cx));
    cx.run_until_parked();
    assert!(!is_shown("update offer", cx), "it matches again");

    view.update(cx, |this, cx| this.draft(&set("22k"), cx));
    cx.run_until_parked();
    click("update offer", cx);
    click("make changes", cx);
    assert!(!is_shown("update offer", cx));
    cx.simulate_keystrokes("ctrl-s");
    cx.run_until_parked();
    assert_eq!(parts(&project.saved()), [("R1", "22k")]);
    let sheets = std::fs::read_to_string(project.0.join("t.kicad_sch")).unwrap();
    assert!(sheets.contains("\"22k\""), "both files are saved at once");
    wait(cx);
    assert!(!is_shown("update offer", cx));
}

#[gpui::test]
fn what_no_update_puts_right_is_not_offered(cx: &mut TestAppContext) {
    let project = Project::new(Some(BOARD));
    let end = BOARD.rfind("(footprint").unwrap();
    project.write("t.kicad_pcb", &(BOARD[..end].to_owned() + ")"));
    let resistor = sheet(&[("R1", "1k")]);
    project.write("t.kicad_sch", &resistor);
    let (view, cx) = project.window(cx);
    // Now its symbol asks for other footprints.
    let filter = r#"(symbol "R" (property "ki_fp_filters" "C_*" (at 0 0 0))"#;
    project.write("t.kicad_sch", &resistor.replace("(symbol \"R\"", filter));
    wait(cx);
    view.read_with(cx, |this, _| {
        let design = &this.design;
        let differ = compare(&design.schematic, &design.nets, &design.board, Match::Links);
        assert!(matches!(&differ[..], [one] if matches!(one.change, Change::OddFootprint(_))));
    });
    assert!(!is_shown("update offer", cx));
}

#[gpui::test]
fn what_differed_at_first_is_not_offered_once_an_edit_is_undone(cx: &mut TestAppContext) {
    let project = Project::new(Some(BOARD));
    // R1 has another value on the board from the start.
    let end = BOARD.rfind("(footprint").unwrap();
    project.write("t.kicad_pcb", &(BOARD[..end].to_owned() + ")"));
    project.write("t.kicad_sch", &sheet(&[("R1", "10k")]));
    let (view, cx) = project.window(cx);
    cx.run_until_parked();
    assert!(!is_shown("update offer", cx));
    let change = Command::Set {
        items: vec![SheetItem {
            sheet: 0,
            item: ecad_nets::Item::Symbol(0),
        }],
        to: Setting::Field {
            name: "Value".into(),
            to: FieldSetting::Value("4k7".into()),
        },
    };
    view.update(cx, |this, cx| this.draft(&change, cx));
    cx.run_until_parked();
    assert!(is_shown("update offer", cx));
    view.update(cx, |this, _| this.view = View::Schematic);
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert!(!this.drafting.is_unsaved()));
    assert!(!is_shown("update offer", cx), "the schematic is as it was opened");
}

#[gpui::test]
fn on_a_sheet_the_pins_are_joined_as_the_schematic_has_them(cx: &mut TestAppContext) {
    let project = Project::new(Some(BOARD));
    let swapped = sheet(&[("R1", "1k")])
        .replace("(label \"A\"", "(label \"C\"")
        .replace("(label \"B\"", "(label \"A\"")
        .replace("(label \"C\"", "(label \"B\"");
    project.write("t.kicad_sch", &swapped);
    let (view, cx) = project.window(cx);
    view.read_with(cx, |this, _| {
        let design = &this.design;
        let names = |pads: &[Pad]| {
            let name = |pad: &Pad| (pad.number.to_string(), design.net_name(pad.net));
            pads.iter().map(name).collect::<Vec<_>>()
        };
        let pair = |a: &str, b: &str| vec![("1".to_owned(), a.to_owned()), ("2".to_owned(), b.to_owned())];
        assert_eq!(names(&design.board.footprints[0].pads), pair("A", "B"));
        assert_eq!(names(&drawn_pads(design, "R1")), pair("B", "A"));
    });
}

#[gpui::test]
fn a_net_goes_from_the_list_with_the_edit_that_brought_it(cx: &mut TestAppContext) {
    let project = Project::new(Some(BOARD));
    let (view, cx) = project.window(cx);
    let nets = |cx: &mut VisualTestContext| {
        view.read_with(cx, |this, _| {
            let nets = this.design.facts.net_list.iter();
            nets.map(|&net| this.design.net_name(net)).collect::<Vec<_>>()
        })
    };
    assert_eq!(nets(cx), ["A", "B"]);
    let rename = Command::Set {
        items: vec![SheetItem {
            sheet: 0,
            item: ecad_nets::Item::Label(0),
        }],
        to: Setting::Text("NEW".into()),
    };
    view.update(cx, |this, cx| this.draft(&rename, cx));
    cx.run_until_parked();
    assert_eq!(nets(cx), ["A", "B", "NEW"]);
    view.update(cx, |this, _| this.view = View::Schematic);
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    assert_eq!(nets(cx), ["A", "B"]);
}

/// The copper has the old name until then, so the net with it stays selected.
#[gpui::test]
fn a_net_named_on_the_board_waits_for_the_update(cx: &mut TestAppContext) {
    let project = Project::new(Some(&BOARD.replace("(net \"/B\")", "(net \"Net-(R1-Pad2)\")")));
    // A wire joins the two instead of the labels, so only a pin gives the net its name.
    let (first, second) = (50.8, 50.8 + 10.16);
    let label = |y: f64, n: usize| format!(r#"(label "B" (at 53.34 {y} 0) (uuid "lb{n}"))"#);
    let wire = format!(r#"(wire (pts (xy 53.34 {first}) (xy 53.34 {second})) (uuid "w"))"#);
    let joined = sheet(&[("R1", "1k"), ("R2", "22k")]);
    let joined = joined.replace(&label(first, 0), &wire).replace(&label(second, 1), "");
    project.write("t.kicad_sch", &joined);
    let (view, cx) = project.window(cx);
    view.update(cx, |this, cx| {
        let net = this.design.board.net("Net-(R1-Pad2)").unwrap();
        this.select(Selection::Net(net), false, cx);
    });
    cx.run_until_parked();
    click("box Net name", cx);
    cx.simulate_input("MIDDLE");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert!(this.design.nets.named("/MIDDLE").is_some());
        let net = this.selected_net().unwrap();
        assert_eq!(this.design.net_name(net), "Net-(R1-Pad2)");
    });
    assert!(is_shown("update for name", cx) && !is_shown("box Net name", cx));
    click("update for name", cx);
    let r2 = view.read_with(cx, |this, _| {
        let review = this.board_update.review.as_ref().expect("the button opens the update");
        review.accepted().any(|proposal| proposal.subject == "R2")
    });
    assert!(r2, "R2 is new on the board");
    click("accept R2", cx);
    click("make changes", cx);
    // The selection goes with the copper.
    view.read_with(cx, |this, _| {
        let net = this.selected_net().unwrap();
        assert_eq!(this.design.net_name(net), "MIDDLE");
        assert!(!this.design.net(net).pins.is_empty());
    });
    assert!(!is_shown("update for name", cx));
}
