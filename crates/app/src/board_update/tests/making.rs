//! Choosing among the changes, making them, and taking them back.

use ecad_render::Item;
use gpui::TestAppContext;

use super::{BOARD, Project, click, is_shown, parts, sheet};
use crate::workspace::{Selection, View};

#[gpui::test]
fn what_is_accepted_is_made_as_one_step(cx: &mut TestAppContext) {
    let project = Project::new(Some(BOARD));
    let (view, cx) = project.window(cx);
    cx.simulate_keystrokes("d u");
    cx.run_until_parked();
    for name in ["update window", "change R2", "change R9", "change R1"] {
        assert!(is_shown(name, cx), "{name} is not listed");
    }
    // Nothing is changed before it is asked for, and a part is not taken away unasked.
    view.read_with(cx, |this, _| {
        assert_eq!(parts(&this.design.board), [("R1", "1k"), ("R9", "9k")]);
        let review = this.board_update.review.as_ref().unwrap();
        let accepted: Vec<_> = review.accepted().map(|p| p.subject.as_str()).collect();
        assert_eq!(accepted, ["R2", "R1"]);
    });
    click("accept R9", cx);
    click("accept R1", cx);
    click("make changes", cx);
    assert!(!is_shown("update window", cx));
    view.read_with(cx, |this, _| {
        assert_eq!(parts(&this.design.board), [("R1", "1k"), ("R2", "22k")]);
        // The new part is ready to be dragged.
        assert_eq!(this.selection, Selection::Parts(vec![1]));
        let area = ecad_edit::body(&this.design.board, ecad_edit::Item::Footprint(1));
        assert!(
            area.min.x > ecad_model::mm(40.) || area.min.y > ecad_model::mm(30.),
            "{area:?}"
        );
    });
    cx.simulate_keystrokes("ctrl-s");
    cx.run_until_parked();
    assert_eq!(parts(&project.saved()), [("R1", "1k"), ("R2", "22k")]);
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert_eq!(parts(&this.design.board), [("R1", "1k"), ("R9", "9k")]);
        assert!(this.editing.history().to_undo().is_none(), "it was more than one step");
    });
}

#[gpui::test]
fn building_by_hand_stops_for_an_update(cx: &mut TestAppContext) {
    let project = Project::new(Some(BOARD));
    let (view, cx) = project.window(cx);
    cx.simulate_keystrokes("r a");
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert!(this.assembly.is_some()));
    cx.simulate_keystrokes("d u");
    cx.run_until_parked();
    assert!(is_shown("update window", cx));
    view.read_with(cx, |this, _| assert!(this.assembly.is_none()));
}

#[gpui::test]
fn the_keyboard_goes_through_the_list(cx: &mut TestAppContext) {
    let project = Project::new(Some(BOARD));
    let (view, cx) = project.window(cx);
    cx.simulate_keystrokes("d u");
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert_eq!(this.changing_items(), None));
    // R2 is only on the sheet, and R9 only on the board.
    cx.simulate_keystrokes("down");
    view.read_with(cx, |this, _| {
        assert_eq!(this.changing_items(), Some(vec![]));
        assert_eq!(this.changing_symbols().map(|s| s.len()), Some(1));
        assert!(this.view == View::Schematic);
    });
    cx.simulate_keystrokes("down");
    view.read_with(cx, |this, _| {
        assert!(this.view == View::Board);
        assert_eq!(this.outlined(), [Item::Footprint(1)]);
        assert_eq!(this.chosen_symbols(), []);
    });
    // Space accepts what is chosen, and Enter makes the changes.
    cx.simulate_keystrokes("space enter");
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert_eq!(parts(&this.design.board), [("R1", "10k"), ("R2", "22k")]);
        assert_eq!(this.changing_items(), None);
    });
}

#[gpui::test]
fn a_whole_kind_is_taken_at_once_and_escape_changes_nothing(cx: &mut TestAppContext) {
    let project = Project::new(Some(BOARD));
    let (view, cx) = project.window(cx);
    cx.simulate_keystrokes("d u");
    cx.run_until_parked();
    let count = |cx: &mut gpui::VisualTestContext| {
        view.read_with(cx, |this, _| {
            this.board_update.review.as_ref().unwrap().accepted().count()
        })
    };
    click("all Remove", cx);
    assert_eq!(count(cx), 3);
    for name in ["all Remove", "all Add", "all Change value"] {
        click(name, cx);
    }
    assert_eq!(count(cx), 0);
    // With nothing accepted the button does nothing.
    click("make changes", cx);
    assert!(is_shown("update window", cx));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert!(!this.shows_update());
        assert_eq!(parts(&this.design.board), [("R1", "1k"), ("R9", "9k")]);
        assert!(this.editing.history().to_undo().is_none());
    });
}

#[gpui::test]
fn an_empty_board_gets_all_parts(cx: &mut TestAppContext) {
    let project = Project::new(None);
    let (view, cx) = project.window(cx);
    view.read_with(cx, |this, _| assert!(!this.design.has_board));
    cx.simulate_keystrokes("d u");
    cx.run_until_parked();
    click("make changes", cx);
    view.read_with(cx, |this, _| {
        assert!(this.design.has_board);
        assert_eq!(parts(&this.design.board), [("R1", "10k"), ("R2", "22k")]);
        assert_eq!(this.selection, Selection::Parts(vec![0, 1]));
    });
    cx.simulate_keystrokes("ctrl-s");
    cx.run_until_parked();
    let saved = project.saved();
    assert_eq!(parts(&saved), [("R1", "10k"), ("R2", "22k")]);
    let nets: Vec<_> = saved
        .footprints
        .iter()
        .flat_map(|f| &f.pads)
        .map(|p| &*saved.nets[p.net.0 as usize].name)
        .collect();
    assert_eq!(nets, ["/A", "/B", "/A", "/B"]);
}

#[gpui::test]
fn a_board_that_matches_is_said_to(cx: &mut TestAppContext) {
    let project = Project::new(Some(BOARD));
    // The other part has no symbol to be linked to, so it is gone from this one.
    let end = BOARD.rfind("(footprint").unwrap();
    project.write("t.kicad_pcb", &(BOARD[..end].to_owned() + ")"));
    project.write("t.kicad_sch", &sheet(&[("R1", "1k")]));
    let (view, cx) = project.window(cx);
    cx.simulate_keystrokes("d u");
    cx.run_until_parked();
    assert!(!is_shown("update window", cx));
    view.read_with(cx, |this, _| {
        let said = this.toast.as_ref().map(|toast| toast.text.to_string());
        assert_eq!(said.as_deref(), Some("The board already matches the schematic."));
    });
}
