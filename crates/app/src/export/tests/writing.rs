use super::*;

#[gpui::test]
fn a_set_goes_to_a_folder_and_again_without_asking(cx: &mut TestAppContext) {
    let here = Folder::new("folder");
    let (view, cx) = shown(here.design(SMALL), cx);
    click("Export files", cx);
    let files = names(&here.at("fab"));
    view.update(cx, |this, _| assert_eq!(written(this), Some(files.len())));
    for ending in [
        "-F_Cu.gbr",
        "-Edge_Cuts.gbr",
        "-PTH.drl",
        "-job.gbrjob",
        "-positions.csv",
    ] {
        assert!(files.iter().any(|name| name.ends_with(ending)), "{ending} in {files:?}");
    }
    assert!(cx.debug_bounds("Done").is_some());

    // Enter closes the window, and what it writes the second time is its own.
    enter(cx);
    assert!(cx.debug_bounds("export").is_none());
    cx.simulate_keystrokes("f f");
    enter(cx);
    assert!(!cx.has_pending_prompt());
    view.update(cx, |this, _| assert_eq!(written(this), Some(files.len())));
    assert_eq!(names(&here.at("fab")), files);
}

#[gpui::test]
fn a_set_goes_to_one_zip_file_where_the_user_says(cx: &mut TestAppContext) {
    let here = Folder::new("zip");
    let (view, cx) = shown(here.design(SMALL), cx);
    click("One zip file", cx);
    click("choose place", cx);
    let chosen = here.at("for the maker");
    cx.simulate_new_path_selection(|_| Some(chosen));
    cx.run_until_parked();
    click("Export files", cx);
    view.update(cx, |this, _| assert!(written(this).is_some()));
    assert_eq!(names(&here.0), ["for the maker.zip", "small.kicad_pcb"]);
    let zip = fs::read(here.at("for the maker.zip")).unwrap();
    assert!(zip.starts_with(b"PK\x03\x04"));
}

#[gpui::test]
fn files_of_others_are_replaced_only_when_the_user_says_so(cx: &mut TestAppContext) {
    let here = Folder::new("others");
    let (view, cx) = shown(here.design(SMALL), cx);
    click("Export files", cx);
    let copper = names(&here.at("fab"))
        .into_iter()
        .find(|name| name.ends_with("F_Cu.gbr"))
        .unwrap();
    let copper = here.at("fab").join(copper);
    let ours = fs::read(&copper).unwrap();
    fs::write(&copper, "changed by hand").unwrap();
    fs::write(here.at("fab").join("notes.txt"), "for the maker").unwrap();

    enter(cx);
    cx.simulate_keystrokes("f f");
    enter(cx);
    let (question, detail) = cx.pending_prompt().expect("it asks");
    assert_eq!(question, "Replace 1 file in fab?");
    assert!(detail.contains("F_Cu.gbr") && !detail.contains("notes"), "{detail}");
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(fs::read(&copper).unwrap(), b"changed by hand");
    view.update(cx, |this, _| {
        assert_eq!(this.export.note.as_deref(), Some("Nothing was written."));
    });

    click("Export files", cx);
    cx.simulate_prompt_answer("Replace");
    cx.run_until_parked();
    assert_eq!(fs::read(&copper).unwrap().len(), ours.len());
    assert_eq!(fs::read(here.at("fab").join("notes.txt")).unwrap(), b"for the maker");
}

#[gpui::test]
fn stopping_leaves_nothing_behind(cx: &mut TestAppContext) {
    let here = Folder::new("stop");
    let (view, cx) = shown(here.design(SMALL), cx);
    click_at_once("Export files", cx);
    click_at_once("Stop", cx);
    cx.run_until_parked();
    view.update(cx, |this, _| {
        assert_eq!(this.export.note.as_deref(), Some("Stopped. Nothing was written."));
    });
    assert_eq!(names(&here.0), ["small.kicad_pcb"]);
    // It can be tried again.
    click("Export files", cx);
    view.update(cx, |this, _| assert!(written(this).is_some()));
}

#[gpui::test]
fn files_of_a_window_that_was_closed_are_made_all_the_same(cx: &mut TestAppContext) {
    let here = Folder::new("closed");
    let (view, cx) = shown(here.design(SMALL), cx);
    view.update_in(cx, |this, window, cx| {
        this.export_main(window, cx);
        this.close_overlay(window, cx);
        this.set_design(crate::example::design(), None, cx);
    });
    cx.run_until_parked();
    assert!(names(&here.at("fab")).iter().any(|name| name.starts_with("small-")));
    // What it wrote is still told of.
    cx.simulate_keystrokes("f f");
    assert!(cx.debug_bounds("Done").is_some());
}

#[cfg(unix)]
#[gpui::test]
fn a_folder_that_cannot_be_written_is_named(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;
    let here = Folder::new("locked");
    let locked = here.at("locked");
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    let (view, cx) = shown(here.design(SMALL), cx);
    click("choose place", cx);
    cx.simulate_path_prompt_response(|_| Some(vec![locked.clone()]));
    cx.run_until_parked();
    click("Export files", cx);
    view.update(cx, |this, _| {
        let note = this.export.note.clone().unwrap_or_default();
        assert_eq!(
            note,
            "Nothing was written, as you may not write to locked. Choose another place."
        );
    });
    assert!(names(&locked).is_empty());
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
}

#[gpui::test]
fn without_a_board_there_is_nothing_to_export(cx: &mut TestAppContext) {
    let full = crate::example::design();
    let (view, cx) = shown(Design::new(Default::default(), full.schematic), cx);
    assert!(cx.debug_bounds("export").is_none());
    view.update(cx, |this, _| assert!(!this.is_available("export")));
}

#[gpui::test]
fn a_design_without_a_file_asks_where_to_first(cx: &mut TestAppContext) {
    let here = Folder::new("example");
    let (view, cx) = shown(crate::example::design(), cx);
    click("Export files", cx);
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![here.at("made")]));
    cx.run_until_parked();
    click("Export files", cx);
    view.update(cx, |this, _| {
        assert_eq!(written(this), Some(names(&here.at("made")).len()))
    });
}

#[gpui::test]
fn a_drawing_of_the_board_can_go_alone(cx: &mut TestAppContext) {
    let here = Folder::new("pdf");
    let (view, cx) = shown(here.design(SMALL), cx);
    for kind in [
        "Gerber X2 and drill files",
        "Bill of materials",
        "Pick and place",
        "Board drawing",
    ] {
        click(kind, cx);
    }
    click("Export files", cx);
    view.update(cx, |this, _| assert_eq!(written(this), Some(1)));
    let files = names(&here.at("fab"));
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(files[0].ends_with("-board.pdf"), "{files:?}");
    let pdf = fs::read(here.at("fab").join(&files[0])).unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
}
