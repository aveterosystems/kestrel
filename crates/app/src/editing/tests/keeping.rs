//! Saving, and asking before anything is lost.

use super::*;

#[gpui::test]
fn unsaved_changes_are_asked_about(cx: &mut TestAppContext) {
    let file = Copy::new();
    let other = Copy::new();
    let (view, cx) = window(&file, cx);
    let nudge = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        view.update_in(cx, |this, window, cx| {
            this.panes_focus[1].focus(window, cx);
            this.select(Selection::Parts(vec![0]), false, cx);
        });
        cx.simulate_keystrokes("right");
        cx.run_until_parked();
    };
    nudge(&view, cx);
    assert!(!cx.simulate_close() && cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(place(&file.board(), "R1").0, 110.);
    view.read_with(cx, |this, _| assert!(this.has_changes()));

    // Another design opens only once the changes are saved.
    view.update_in(cx, |this, window, cx| this.open_file(other.path(), window, cx));
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert_eq!(this.file, Some(file.path())));
    cx.simulate_prompt_answer("Save");
    cx.run_until_parked();
    assert_eq!(place(&file.board(), "R1").0, 111.);
    view.read_with(cx, |this, _| {
        assert!(this.file == Some(other.path()) && !this.has_changes())
    });

    // Without saving they are gone.
    nudge(&view, cx);
    view.update_in(cx, |this, window, cx| this.open_file(file.path(), window, cx));
    cx.simulate_prompt_answer("Don't save");
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert_eq!(this.file, Some(file.path())));
    assert_eq!(place(&other.board(), "R1").0, 110.);
    // With nothing to lose nobody is asked.
    assert!(cx.simulate_close());
}

#[gpui::test]
fn a_file_changed_by_another_program_is_not_written_over_unasked(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    view.update(cx, |this, cx| this.select(Selection::Parts(vec![0]), false, cx));
    run(&view, cx, "rotate");
    let theirs = file.text().replace("Rev A", "Rev Beta");
    fs::write(file.path(), &theirs).unwrap();
    run(&view, cx, "save");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(file.text(), theirs);
    view.read_with(cx, |this, _| assert!(this.has_changes()));
    run(&view, cx, "save");
    cx.simulate_prompt_answer("Save anyway");
    cx.run_until_parked();
    assert_eq!(place(&file.board(), "R1").2, 90.);
    assert!(file.text().contains("Rev A"));
    // What the other program wrote is still beside it.
    let kept = fs::read_to_string(file.0.join("small.kicad_pcb-bak")).unwrap();
    assert_eq!(kept, theirs);
}

#[gpui::test]
fn a_save_that_fails_loses_nothing(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = file.text();
    view.update(cx, |this, cx| this.select(Selection::Parts(vec![0]), false, cx));
    run(&view, cx, "rotate");
    let mut rights = fs::metadata(file.path()).unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(file.path(), rights).unwrap();
    run(&view, cx, "save");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    cx.run_until_parked();
    assert_eq!(file.text(), before);
    assert_eq!(part(&view, cx, "R1").2, 90.);
    view.read_with(cx, |this, _| assert!(this.has_changes()));
}

#[gpui::test]
fn a_file_of_a_newer_kicad_is_never_saved(cx: &mut TestAppContext) {
    let file = Copy::new();
    fs::write(file.path(), file.text().replace("20260206", "20990101")).unwrap();
    let (view, cx) = window(&file, cx);
    let before = file.text();
    view.update(cx, |this, cx| this.select(Selection::Parts(vec![0]), false, cx));
    run(&view, cx, "rotate");
    run(&view, cx, "save");
    assert!(
        said(&view, cx).starts_with("small.kicad_pcb cannot be saved."),
        "{}",
        said(&view, cx)
    );
    assert_eq!(file.text(), before);
    // And whoever leaves is told that the changes go.
    assert!(!cx.simulate_close());
    cx.simulate_prompt_answer("Cancel");
}

#[gpui::test]
fn the_example_says_that_it_has_no_file(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    view.update(cx, |this, cx| {
        let free = |i: &usize| !Item::Footprint(*i as u32).is_locked(&this.design.board);
        let part = (0..this.design.board.footprints.len()).find(free).unwrap();
        this.select(Selection::Parts(vec![part]), false, cx);
    });
    run(&view, cx, "rotate");
    view.read_with(cx, |this, _| assert_eq!(this.command_title("undo"), "Undo rotate"));
    run(&view, cx, "save");
    assert_eq!(said(&view, cx), "The example has no file, so it cannot be saved.");
    assert!(cx.simulate_close());
}
