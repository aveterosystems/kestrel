//! Saving, asking before anything is lost, and other programs that write the same files.

use std::{fs, time::Duration};

use super::*;

/// The text of a file of the project.
fn text(project: &Project, name: &str) -> String {
    fs::read_to_string(project.0.join(name)).unwrap()
}

fn wait(cx: &mut VisualTestContext, seconds: u64) {
    for _ in 0..seconds {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
}

fn nudge_r2(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    click(view, cx, (50.8, 66.04));
    press(cx, "right");
}

fn place_in(schematic: &ecad_model::Schematic, sheet: usize, symbol: usize) -> (f64, f64) {
    millimetres(schematic.sheets[sheet].symbols[symbol].place.at)
}

#[gpui::test]
fn only_what_changed_is_written(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let (top, below) = (text(&project, "t.kicad_sch"), text(&project, "below.kicad_sch"));
    assert!(view.read_with(cx, |this, _| this.why_not("save").is_some()));
    nudge_r2(&view, cx);
    view.read_with(cx, |this, _| assert!(this.has_changes()));
    run(&view, cx, "save");
    assert_eq!(said(&view, cx), "Saved t.kicad_sch.");
    assert_eq!(place_in(&project.saved(), 0, 1), (52.07, 66.04));
    assert_eq!(text(&project, "below.kicad_sch"), below);
    assert!(!project.0.join("below.kicad_sch-bak").exists());
    // Its own save is no news to it.
    wait(cx, 10);
    view.read_with(cx, |this, _| {
        assert!(!this.has_changes());
        assert!(this.why_not("undo").is_none());
    });
    // Going back is a change again, and leads to the very file there was.
    run(&view, cx, "undo");
    view.read_with(cx, |this, _| assert!(this.has_changes()));
    run(&view, cx, "save");
    assert_eq!(text(&project, "t.kicad_sch"), top);
}

#[gpui::test]
fn unsaved_changes_are_asked_about(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    nudge_r2(&view, cx);
    assert!(!cx.simulate_close() && cx.has_pending_prompt());
    let (words, _) = cx.pending_prompt().unwrap();
    assert_eq!(words, "Save the changes to t.kicad_sch?");
    cx.simulate_prompt_answer("Save");
    cx.run_until_parked();
    assert_eq!(place_in(&project.saved(), 0, 1), (52.07, 66.04));
}

#[gpui::test]
fn a_sheet_changed_by_another_program_is_not_written_over_unasked(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    nudge_r2(&view, cx);
    let theirs = text(&project, "t.kicad_sch").replace("10k", "4k7 ");
    project.write("t.kicad_sch", &theirs);
    // The change made here stays, and the user hears of the other.
    wait(cx, 5);
    assert!(said(&view, cx).starts_with("Another program has changed the schematic too."));
    assert_eq!(place_of(&view, cx, "R2"), (52.07, 66.04));
    run(&view, cx, "save");
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(text(&project, "t.kicad_sch"), theirs);
    run(&view, cx, "save");
    cx.simulate_prompt_answer("Save anyway");
    cx.run_until_parked();
    assert_eq!(place_in(&project.saved(), 0, 1), (52.07, 66.04));
    assert_eq!(text(&project, "t.kicad_sch-bak"), theirs);
}

/// Without changes of its own the window follows what another program does, and with some to another sheet it does so
/// once those are saved.
#[gpui::test]
fn what_another_program_does_is_taken_over_when_nothing_is_lost(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    nudge_r2(&view, cx);
    let theirs = text(&project, "below.kicad_sch").replace("100n", "220n ");
    project.write("below.kicad_sch", &theirs);
    wait(cx, 10);
    run(&view, cx, "save");
    assert!(!cx.has_pending_prompt(), "it writes another file");
    assert_eq!(text(&project, "below.kicad_sch"), theirs);
    wait(cx, 10);
    view.read_with(cx, |this, _| {
        let c1 = &this.design.schematic.sheets[1].symbols[0];
        assert_eq!(&*c1.properties[1].text.text, "220n ");
        assert!(!this.has_changes());
    });
    assert_eq!(place_of(&view, cx, "R2"), (52.07, 66.04));
}

#[gpui::test]
fn changes_come_back_after_the_program_stopped(cx: &mut TestAppContext) {
    let project = Project::new();
    let before = text(&project, "t.kicad_sch");
    {
        let (view, cx) = window(&project, cx);
        nudge_r2(&view, cx);
        wait(cx, 5);
        view.update_in(cx, |_, window, _| window.remove_window());
    }
    cx.run_until_parked();
    let (view, cx) = open(crate::example::design(), cx);
    view.update_in(cx, |this, window, cx| {
        this.editing.recovery = Recovery::new(Some(project.0.join("recovery")));
        this.open_file(project.path(), window, cx);
    });
    cx.run_until_parked();
    let (words, _) = cx.pending_prompt().unwrap();
    assert_eq!(words, "Restore the changes to t.kicad_sch that were not saved?");
    cx.simulate_prompt_answer("Restore");
    cx.run_until_parked();
    assert_eq!(place_of(&view, cx, "R2"), (52.07, 66.04));
    view.read_with(cx, |this, _| assert!(this.has_changes()));
    assert_eq!(text(&project, "t.kicad_sch"), before);
    wait(cx, 10);
    assert_eq!(
        place_of(&view, cx, "R2"),
        (52.07, 66.04),
        "the file is no newer than the copy"
    );
    run(&view, cx, "save");
    assert_eq!(place_in(&project.saved(), 0, 1), (52.07, 66.04));
    let left = fs::read_dir(project.0.join("recovery")).unwrap().count();
    assert_eq!(left, 0);
}

#[gpui::test]
fn the_project_is_copied_with_what_is_not_saved(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let before = text(&project, "t.kicad_sch");
    nudge_r2(&view, cx);
    run(&view, cx, "saveas");
    cx.simulate_new_path_selection(|_| Some(project.0.join("new")));
    cx.run_until_parked();
    let new = project.0.join("new/new.kicad_sch");
    view.read_with(cx, |this, _| {
        assert!(this.file == Some(new.clone()) && !this.has_changes());
    });
    let copy = ecad_kicad::load_schematic(&new).unwrap().schematic;
    assert_eq!(place_in(&copy, 0, 1), (52.07, 66.04));
    assert_eq!(&*copy.sheets[0].symbols[1].instances[0].reference, "R2");
    assert_eq!(text(&project, "t.kicad_sch"), before);
}

#[gpui::test]
fn a_save_that_fails_loses_nothing(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    nudge_r2(&view, cx);
    let mut rights = fs::metadata(project.path()).unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(project.path(), rights).unwrap();
    run(&view, cx, "save");
    cx.simulate_prompt_answer("OK");
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert!(this.has_changes()));
    assert_eq!(place_of(&view, cx, "R2"), (52.07, 66.04));
}
