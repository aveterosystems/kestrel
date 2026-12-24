//! Changes that were not saved when the program stopped.

use std::time::{Duration, SystemTime};

use super::{
    refilling::{copper, nudge, right_copper, switch_off, with_area},
    *,
};

/// Lets enough time go by for a copy to be written, once more after new copper has come to the areas.
fn wait(cx: &mut VisualTestContext) {
    for _ in 0..2 {
        cx.executor().advance_clock(Duration::from_secs(3));
        cx.run_until_parked();
    }
}

/// How many whole copies there are.
fn copies(file: &Copy) -> usize {
    let folders = fs::read_dir(file.recovery()).into_iter().flatten();
    let whole = |e: &fs::DirEntry| e.path().join("board.kicad_pcb").exists();
    folders.filter(|e| whole(e.as_ref().unwrap())).count()
}

/// Turns the first part that is not locked.
fn turn_a_part(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update(cx, |this, cx| {
        let part = this.design.board.footprints.iter().position(|f| !f.locked).unwrap();
        this.select(Selection::Parts(vec![part]), false, cx);
    });
    run(view, cx, "rotate");
}

/// Turns a part, and ends the program without a word once the copy is written.
fn stop_in_the_middle(file: &Copy, cx: &mut TestAppContext) {
    let (view, cx) = window(file, cx);
    turn_a_part(&view, cx);
    wait(cx);
    assert_eq!(copies(file), 1);
    view.update_in(cx, |_, window, _| window.remove_window());
    drop(view);
    cx.run_until_parked();
    assert_eq!(copies(file), 1);
}

/// Opens a file in a new window, as a new start of the program does.
fn opened<'a>(file: &Copy, path: PathBuf, cx: &'a mut TestAppContext) -> Window<'a> {
    let (view, cx) = open(crate::example::design(), cx);
    view.update_in(cx, |this, window, cx| {
        this.editing.recovery = Recovery::new(Some(file.recovery()));
        this.open_file(path, window, cx);
    });
    cx.run_until_parked();
    (view, cx)
}

#[gpui::test]
fn changes_come_back_after_the_program_stopped(cx: &mut TestAppContext) {
    let file = Copy::new();
    let before = file.text();
    stop_in_the_middle(&file, cx);
    assert_eq!(file.text(), before);

    let (view, cx) = opened(&file, file.path(), cx);
    let (words, detail) = cx.pending_prompt().unwrap();
    assert_eq!(words, "Restore the changes to small.kicad_pcb that were not saved?");
    assert_eq!(detail, "They were made less than a minute ago and are still here.");
    assert_eq!(part(&view, cx, "R1").2, 0.);
    cx.simulate_prompt_answer("Restore");
    cx.run_until_parked();
    assert_eq!(part(&view, cx, "R1").2, 90.);
    view.read_with(cx, |this, _| {
        assert!(this.has_changes() && this.file == Some(file.path()));
        assert!(this.why_not("undo").is_some());
    });
    assert_eq!(copies(&file), 1);

    // Going on with it, and back again, does not make it the saved board.
    view.update(cx, |this, cx| this.select(Selection::Parts(vec![0]), false, cx));
    run(&view, cx, "rotate");
    run(&view, cx, "undo");
    view.read_with(cx, |this, _| assert!(this.has_changes()));
    run(&view, cx, "save");
    assert_eq!(place(&file.board(), "R1").2, 90.);
    assert_eq!(copies(&file), 0);
    let kept = fs::read_to_string(file.0.join("small.kicad_pcb-bak")).unwrap();
    assert_eq!(kept, before);
    view.read_with(cx, |this, _| assert!(!this.has_changes()));
}

#[gpui::test]
fn areas_that_were_old_when_the_program_stopped_are_filled(cx: &mut TestAppContext) {
    for old in [true, false] {
        let file = with_area();
        let (view, wcx) = window(&file, cx);
        if old {
            switch_off(&view, wcx);
        }
        nudge(&view, wcx);
        wait(wcx);
        assert_eq!(copies(&file), 1);
        let before = copper(&view, wcx);
        view.update_in(wcx, |_, window, _| window.remove_window());
        drop(view);
        wcx.run_until_parked();

        let (view, wcx) = opened(&file, file.path(), wcx);
        wcx.simulate_prompt_answer("Restore");
        view.read_with(wcx, |this, _| assert!(!this.will_refill()));
        wcx.run_until_parked();
        let after = copper(&view, wcx);
        view.read_with(wcx, |this, _| {
            assert!(!this.areas_are_old());
            assert_eq!(after, right_copper(&this.design.board));
        });
        assert_eq!(after != before, old);
    }
}

/// Where KiCad finds every part of a board.
fn places_by_kicad(file: &Copy) -> Vec<String> {
    let kicad =
        std::env::var("KICAD_CLI").unwrap_or_else(|_| "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli".into());
    let list = file.0.join("places.csv");
    let run = std::process::Command::new(kicad)
        .args(["pcb", "export", "pos", "--format", "csv", "--units", "mm", "-o"])
        .args([&list, &file.path()])
        .output()
        .unwrap();
    assert!(run.status.success(), "{run:?}");
    fs::read_to_string(list).unwrap().lines().map(str::to_owned).collect()
}

#[gpui::test]
#[ignore = "needs the corpus and KiCad"]
fn a_real_board_comes_back_as_kicad_reads_it(cx: &mut TestAppContext) {
    let home = std::env::var("HOME").unwrap();
    let root = std::env::var("ECAD_CORPUS").unwrap_or(format!("{home}/.cache/ecad-corpus"));
    let board = Path::new(&root).join("kicad/demos/royalblue54L_feather/RoyalBlue54L-Feather.kicad_pcb");
    let (restored, saved) = (Copy::new(), Copy::new());
    for file in [&restored, &saved] {
        fs::copy(&board, file.path()).unwrap();
    }
    let before = places_by_kicad(&restored);
    stop_in_the_middle(&restored, cx);
    let (view, wcx) = opened(&restored, restored.path(), cx);
    wcx.simulate_prompt_answer("Restore");
    wcx.run_until_parked();
    run(&view, wcx, "save");

    // It is the file that saving without a stop gives.
    let (view, wcx) = window(&saved, cx);
    turn_a_part(&view, wcx);
    run(&view, wcx, "save");
    assert!(restored.text() == saved.text());

    let after = places_by_kicad(&restored);
    let changed: Vec<_> = before.iter().zip(&after).filter(|(a, b)| a != b).collect();
    assert_eq!((before.len(), changed.len()), (after.len(), 1), "{changed:?}");
    let angle = |line: &str| line.split(',').nth_back(1).unwrap().parse::<f64>().unwrap();
    let turned = angle(changed[0].1) - angle(changed[0].0);
    assert_eq!(turned.rem_euclid(360.), 90., "{changed:?}");
}

#[gpui::test]
fn a_restored_board_is_not_written_over_what_another_program_did(cx: &mut TestAppContext) {
    let file = Copy::new();
    stop_in_the_middle(&file, cx);
    let theirs = file.text().replace("Rev A", "Rev Beta");
    fs::write(file.path(), &theirs).unwrap();
    let (view, cx) = opened(&file, file.path(), cx);
    let (_, detail) = cx.pending_prompt().unwrap();
    assert!(detail.contains("The file has been written since then"), "{detail}");
    cx.simulate_prompt_answer("Restore");
    cx.run_until_parked();
    run(&view, cx, "save");
    let (words, _) = cx.pending_prompt().unwrap();
    assert!(words.starts_with("Another program has changed"), "{words}");
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(file.text(), theirs);
    assert_eq!(copies(&file), 1);
}

#[gpui::test]
fn a_copy_can_wait_or_go(cx: &mut TestAppContext) {
    let file = Copy::new();
    stop_in_the_middle(&file, cx);
    let (view, cx) = opened(&file, file.path(), cx);
    cx.simulate_prompt_answer("Later");
    cx.run_until_parked();
    assert_eq!(part(&view, cx, "R1").2, 0.);
    assert_eq!(copies(&file), 1);
    // What is changed now does not take its place.
    view.update(cx, |this, cx| this.select(Selection::Parts(vec![0]), false, cx));
    run(&view, cx, "rotateback");
    wait(cx);
    assert_eq!(copies(&file), 2);
    view.update_in(cx, |this, window, cx| this.open_file(file.path(), window, cx));
    cx.simulate_prompt_answer("Don't save");
    cx.run_until_parked();
    assert_eq!(copies(&file), 1);
    cx.simulate_prompt_answer("Discard");
    cx.run_until_parked();
    assert_eq!(copies(&file), 0);
    assert!(!cx.has_pending_prompt());
}

#[gpui::test]
fn a_copy_goes_with_the_changes_in_it(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    view.update(cx, |this, cx| this.select(Selection::Parts(vec![0]), false, cx));
    run(&view, cx, "rotate");
    assert_eq!(copies(&file), 0);
    wait(cx);
    assert_eq!(copies(&file), 1);
    run(&view, cx, "undo");
    assert_eq!(copies(&file), 0);
    run(&view, cx, "redo");
    wait(cx);
    assert_eq!(copies(&file), 1);
    run(&view, cx, "save");
    assert_eq!(copies(&file), 0);
    // What is undone after a save is a change again.
    run(&view, cx, "undo");
    wait(cx);
    assert_eq!(copies(&file), 1);
    assert!(!cx.simulate_close());
    cx.simulate_prompt_answer("Don't save");
    cx.run_until_parked();
    assert_eq!(copies(&file), 0);
}

#[gpui::test]
fn a_hand_that_does_not_rest_gets_a_copy_all_the_same(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    view.update(cx, |this, cx| this.select(Selection::Parts(vec![0]), false, cx));
    for n in 0..20 {
        view.update(cx, |this, cx| this.nudge_key("Right", cx));
        cx.executor().advance_clock(Duration::from_millis(1500));
        cx.run_until_parked();
        assert!(n < 15 || copies(&file) == 1);
    }
}

/// Both windows hold a copy of their own, and neither is asked about the other's.
#[gpui::test]
fn two_windows_with_one_project_keep_apart(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (first, second) = (window(&file, cx).0, window(&file, cx).0);
    let handles = cx.windows();
    for (view, handle, id) in [(&first, handles[0], "rotate"), (&second, handles[1], "rotateback")] {
        view.update(cx, |this, cx| this.select(Selection::Parts(vec![0]), false, cx));
        handle
            .update(cx, |_, window, cx| view.update(cx, |this, cx| this.run(id, window, cx)))
            .unwrap();
    }
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert_eq!(copies(&file), 2);
    let (view, cx) = opened(&file, file.path(), cx);
    assert!(!cx.has_pending_prompt());
    drop(view);
}

#[gpui::test]
fn a_project_that_was_moved_is_known_again(cx: &mut TestAppContext) {
    let file = Copy::new();
    stop_in_the_middle(&file, cx);
    let elsewhere = file.0.join("moved");
    fs::create_dir(&elsewhere).unwrap();
    // As long as the project is where it was, a copy of it is another one.
    let moved = elsewhere.join("small.kicad_pcb");
    fs::copy(file.path(), &moved).unwrap();
    {
        let (_, cx) = opened(&file, moved.clone(), cx);
        assert!(!cx.has_pending_prompt());
    }
    fs::rename(file.path(), &moved).unwrap();
    let (view, cx) = opened(&file, moved.clone(), cx);
    cx.simulate_prompt_answer("Restore");
    cx.run_until_parked();
    run(&view, cx, "save");
    let saved = ecad_kicad::load_board(&moved).unwrap().board;
    assert_eq!(place(&saved, "R1").2, 90.);
    assert!(!file.path().exists());
}

#[gpui::test]
fn a_disk_that_takes_no_copy_is_told_about_once(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    // A file where the folder should be fails as surely as a full disk does.
    fs::write(file.recovery(), "").unwrap();
    view.update(cx, |this, cx| this.select(Selection::Parts(vec![0]), false, cx));
    run(&view, cx, "rotate");
    wait(cx);
    assert!(said(&view, cx).starts_with("Save soon: no recovery copy can be kept."));
    view.update(cx, |this, _| this.toast = None);
    run(&view, cx, "rotate");
    wait(cx);
    assert_eq!(said(&view, cx), "");
    assert!(!cx.has_pending_prompt());
    run(&view, cx, "save");
    assert_eq!(place(&file.board(), "R1").2, 180.);
}

/// What was left of a copy that was never whole goes, but not while it could still be in the making.
#[gpui::test]
fn scraps_are_cleared_after_a_day(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (new, old) = (file.recovery().join("new"), file.recovery().join("old"));
    for folder in [&new, &old] {
        fs::create_dir_all(folder).unwrap();
    }
    let two_days_ago = SystemTime::now() - Duration::from_secs(48 * 3600);
    let mut open = fs::File::options();
    #[cfg(not(windows))]
    open.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Windows opens a folder only when asked with FILE_FLAG_BACKUP_SEMANTICS, here to write its attributes.
        open.access_mode(0x100).custom_flags(0x0200_0000);
    }
    open.open(&old).unwrap().set_modified(two_days_ago).unwrap();
    let (_, cx) = opened(&file, file.path(), cx);
    assert!(new.exists() && !old.exists() && !cx.has_pending_prompt());
}
