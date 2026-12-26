//! Saving versions in git, what each did, and bringing one back.

use ecad_compare::versions::revisions;

use super::*;
use crate::layout::Panel;

fn subjects(file: &Copy) -> Vec<String> {
    revisions(&file.path()).into_iter().map(|v| v.subject).collect()
}

fn turn(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update(cx, |this, cx| this.select(Selection::Parts(vec![0]), false, cx));
    run(view, cx, "rotate");
}

/// Opens the popover, types and presses Enter.
fn keep(words: &str, view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    run(view, cx, "version");
    cx.simulate_input(words);
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

#[gpui::test]
fn a_version_holds_what_was_on_show(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    keep("As it came", &view, cx);
    assert_eq!(said(&view, cx), "Saved version “As it came”.");
    // What is not saved yet is saved first, and without words of the user's own it says what changed.
    turn(&view, cx);
    keep("", &view, cx);
    assert_eq!(place(&file.board(), "R1").2, 90.);
    assert_eq!(subjects(&file), ["R1: angle 0° to 90°", "As it came"]);
    view.read_with(cx, |this, _| assert!(!this.has_changes()));
    keep("Again", &view, cx);
    assert_eq!(said(&view, cx), "Nothing has changed since the last version.");
    assert_eq!(subjects(&file).len(), 2);
}

#[gpui::test]
fn a_version_comes_back_and_so_does_what_it_replaced(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    keep("First", &view, cx);
    turn(&view, cx);
    let bring_back = |at: usize, view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        let version = revisions(&file.path()).remove(at);
        view.update_in(cx, |this, window, cx| this.ask_to_bring_back(version, window, cx));
        assert!(cx.has_pending_prompt());
    };
    bring_back(0, &view, cx);
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(subjects(&file), ["First"]);
    bring_back(0, &view, cx);
    cx.simulate_prompt_answer("Bring back");
    cx.run_until_parked();
    assert_eq!((place(&file.board(), "R1").2, part(&view, cx, "R1").2), (0., 0.));
    let wanted = ["Bring back “First”", "Before bringing back “First”", "First"];
    assert_eq!(subjects(&file), wanted);
    bring_back(1, &view, cx);
    cx.simulate_prompt_answer("Bring back");
    cx.run_until_parked();
    assert_eq!((place(&file.board(), "R1").2, part(&view, cx, "R1").2), (90., 90.));
    view.read_with(cx, |this, _| assert!(!this.has_changes()));
}

/// The panel reads each version from its own files, whatever is on show.
#[gpui::test]
fn the_panel_says_what_each_version_did(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    keep("First", &view, cx);
    turn(&view, cx);
    keep("Second", &view, cx);
    turn(&view, cx);
    view.update(cx, |this, cx| this.change_layout(cx, |l| l.show(Panel::Versions, true)));
    for _ in 0..4 {
        cx.run_until_parked();
        view.update(cx, |_, cx| cx.notify());
    }
    let known = view.read_with(cx, |this, _| this.versions.in_words());
    let [second, first] = &known[..] else {
        panic!("{known:?}")
    };
    assert!(second.starts_with("R1: angle 0° to 90°, "), "{second}");
    assert!(first.starts_with("The first version, "), "{first}");
    assert!(first.ends_with("errors"), "{first}");
}

#[gpui::test]
fn a_design_without_a_file_has_no_versions(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    run(&view, cx, "version");
    assert_eq!(said(&view, cx), "Open a project first.");
}
