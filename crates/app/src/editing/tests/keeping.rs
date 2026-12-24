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
    assert!(cx.simulate_close() && cx.simulate_system_quit());
}

#[gpui::test]
fn the_system_is_told_to_wait_while_there_are_changes(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    view.update(cx, |this, cx| this.select(Selection::Parts(vec![0]), false, cx));
    run(&view, cx, "rotate");
    assert!(!cx.simulate_system_quit() && cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    // It asks again each time.
    assert!(!cx.simulate_system_quit() && cx.has_pending_prompt());
    cx.simulate_prompt_answer("Save");
    cx.run_until_parked();
    assert_eq!(place(&file.board(), "R1").2, 90.);
    assert!(cx.simulate_system_quit());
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

/// KiCad's demos have schematics as well, whose nets are not all on the board. None of that may get into the file.
#[gpui::test]
#[ignore = "needs the corpus"]
fn nothing_else_of_a_real_board_changes(cx: &mut TestAppContext) {
    let home = std::env::var("HOME").unwrap();
    let root = std::env::var("ECAD_CORPUS").unwrap_or(format!("{home}/.cache/ecad-corpus"));
    let demos = Path::new(&root).join("kicad/demos");
    let (view, cx) = open(crate::example::design(), cx);
    for name in [
        "royalblue54L_feather/RoyalBlue54L-Feather",
        "jetson-agx-thor-baseboard/jetson-agx-thor-baseboard",
        "vme-wren/vme-wren",
    ] {
        let copy = Copy::new();
        let from = demos.join(name);
        let folder = from.parent().unwrap();
        for entry in fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()) {
            if entry
                .extension()
                .is_some_and(|e| e == "kicad_sch" || e == "kicad_pcb" || e == "kicad_pro")
            {
                fs::copy(&entry, copy.0.join(entry.file_name().unwrap())).unwrap();
            }
        }
        let path = copy.0.join(from.with_extension("kicad_pcb").file_name().unwrap());
        let before = fs::read_to_string(&path).unwrap();
        view.update_in(cx, |this, window, cx| this.open_file(path.clone(), window, cx));
        cx.run_until_parked();
        let part = view.update(cx, |this, cx| {
            assert_eq!(this.file, Some(path.clone()));
            let part = this.design.board.footprints.iter().position(|f| !f.locked).unwrap();
            this.select(Selection::Parts(vec![part]), false, cx);
            this.nudge_key("Right", cx);
            part
        });
        cx.run_until_parked();
        all_has_caught_up(&view, cx);
        run(&view, cx, "save");
        let after = fs::read_to_string(&path).unwrap();
        let changed: Vec<_> = before.lines().zip(after.lines()).filter(|(a, b)| a != b).collect();
        let counts = (before.lines().count(), after.lines().count());
        assert!(
            counts.0 == counts.1 && changed.len() == 1,
            "{name}: {counts:?} {:?}",
            changed.first()
        );
        let now = ecad_kicad::load_board(&path).unwrap().board;
        view.read_with(cx, |this, _| {
            assert_eq!(now.footprints[part].place, this.design.board.footprints[part].place);
        });
    }
}

#[gpui::test]
fn a_project_is_saved_under_another_name(cx: &mut TestAppContext) {
    let file = Copy::new();
    fs::write(
        file.0.join("small.kicad_pro"),
        "{\"meta\": {\"filename\": \"small.kicad_pro\"}}",
    )
    .unwrap();
    fs::write(file.0.join("parts.csv"), "R1").unwrap();
    let (view, cx) = window(&file, cx);
    let before = file.text();
    click(&view, cx, 110., 100.);
    cx.simulate_keystrokes("ctrl-right");
    cx.run_until_parked();
    assert_eq!(part(&view, cx, "R1").0, 111.);

    // A copy leaves everything as it is, unsaved changes too.
    run(&view, cx, "savecopy");
    cx.simulate_new_path_selection(|_| Some(file.0.join("copy")));
    cx.run_until_parked();
    assert_eq!(said(&view, cx), "Saved a copy as copy.");
    let copy = ecad_kicad::load_board(&file.0.join("copy/copy.kicad_pcb"))
        .unwrap()
        .board;
    assert_eq!(place(&copy, "R1").0, 111.);
    assert!(file.0.join("copy/parts.csv").exists() && file.0.join("copy/copy.kicad_pro").exists());
    view.read_with(cx, |this, _| {
        assert!(this.has_changes() && this.file == Some(file.path()))
    });

    // The other goes over to the new one, and the old one stays as it was saved last.
    run(&view, cx, "saveas");
    cx.simulate_new_path_selection(|_| Some(file.0.join("new.kicad_pro")));
    cx.run_until_parked();
    let new = file.0.join("new/new.kicad_pcb");
    assert!(!cx.has_pending_prompt());
    view.read_with(cx, |this, _| {
        assert!(this.file == Some(new.clone()) && !this.has_changes());
        assert_eq!(place(&this.design.board, "R1").0, 111.);
    });
    assert_eq!(file.text(), before);

    // What is there already is never written over.
    run(&view, cx, "saveas");
    cx.simulate_new_path_selection(|_| Some(file.0.join("copy")));
    cx.run_until_parked();
    assert!(said(&view, cx).starts_with("The project could not be copied."));
    view.read_with(cx, |this, _| assert_eq!(this.file, Some(new)));
}
