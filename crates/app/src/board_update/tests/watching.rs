//! The schematic is changed by another program while it is open.

use std::time::Duration;

use gpui::{TestAppContext, VisualTestContext};

use super::{BOARD, PARTS, Project, click, is_shown, parts, sheet};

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
            said.starts_with("The schematic was changed, but could not be read again."),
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
