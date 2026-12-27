//! Arranging the sheet that is on show, by its command.

use ecad_model::Placement;

use super::*;

/// The places of all symbols on the sheet, by their references.
fn places(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<(String, Placement)> {
    let sheet = sheet(view, cx);
    let place = |symbol: &ecad_model::Symbol| (symbol.instances[0].reference.to_string(), symbol.place);
    sheet.symbols.iter().map(place).collect()
}

/// The resistors one far from the other, joined all the same.
fn untidy(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    drag(view, cx, &[(50.8, 66.04), (152.4, 101.6)], NONE);
    let to = spot(view, cx, (152.4, 101.6));
    cx.simulate_mouse_up(to, LEFT, NONE);
    cx.run_until_parked();
}

#[gpui::test]
fn a_sheet_is_arranged_as_one_step_and_the_board_sees_no_difference(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    untidy(&view, cx);
    press(cx, "escape");
    let (before, done) = (places(&view, cx), steps(&view, cx));
    let nets = |cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            let mut nets: Vec<String> = this.design.facts.nets.iter().map(|net| format!("{net:?}")).collect();
            nets.sort();
            nets
        })
    };
    let joined = nets(cx);
    view.read_with(cx, |this, _| assert_eq!(this.command_title("arrange"), "Arrange sheet"));
    run(&view, cx, "arrange");
    all_has_caught_up(&view, cx);
    assert!(said(&view, cx).starts_with("Arranged "), "{}", said(&view, cx));
    assert_ne!(places(&view, cx), before);
    assert_eq!(nets(cx), joined);
    assert_eq!(steps(&view, cx), done + 1);
    view.read_with(cx, |this, _| {
        assert_eq!(this.command_title("undo"), "Undo arrange sheet")
    });
    run(&view, cx, "undo");
    assert_eq!(places(&view, cx), before);
}

#[gpui::test]
fn only_what_is_selected_is_arranged(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    untidy(&view, cx);
    click(&view, cx, (152.4, 101.6));
    let before = places(&view, cx);
    view.read_with(cx, |this, _| {
        assert_eq!(this.command_title("arrange"), "Arrange the selected parts")
    });
    run(&view, cx, "arrange");
    let after = places(&view, cx);
    let place = |all: &[(String, Placement)], name: &str| all.iter().find(|one| one.0 == name).unwrap().1;
    assert_eq!(place(&after, "R1"), place(&before, "R1"), "{}", said(&view, cx));
}

#[gpui::test]
fn an_arrangement_that_is_stopped_or_too_late_changes_nothing(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let before = places(&view, cx);
    view.update(cx, |this, cx| {
        this.arrange_sheet(cx);
        let why = this.why_not("arrange");
        assert_eq!(
            why.as_deref(),
            Some("Already arranging the sheet. Click the status bar to stop.")
        );
        this.stop_action(cx);
    });
    cx.run_until_parked();
    assert_eq!(places(&view, cx), before);
    assert_eq!(said(&view, cx), "Stopped. Nothing was changed.");

    click(&view, cx, (50.8, 50.8));
    view.update(cx, |this, cx| {
        this.arrange_sheet(cx);
        this.nudge_on_sheet("Right", cx);
    });
    let before = places(&view, cx);
    cx.run_until_parked();
    assert_eq!(places(&view, cx), before);
    assert_eq!(said(&view, cx), "The schematic changed in the meantime. Try again.");
}
