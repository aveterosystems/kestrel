//! Parts out of zips: looking at them, turning the model, adding them, and what KiCad gets to know.

use std::fs;

use gpui::{Entity, ExternalPaths, TestAppContext, VisualTestContext};

use super::{Project, SYMBOLS, click, footprint, is_shown, on_show, place_of};
use crate::workspace::Workspace;

#[path = "../../../../parts/src/import/written.rs"]
mod written;

use written::{Written, zip};

const TABLE: &str = "(sym_lib_table\n  (version 7)\n)\n";

impl Project {
    fn zip(&self) -> std::path::PathBuf {
        let four = [("1", -2., -1.), ("2", -2., 1.), ("3", 2., 1.), ("4", 2., -1.)];
        let files = [
            Written::packed(
                "KiCad/parts.kicad_sym",
                SYMBOLS.replace("low noise", "from a zip").as_bytes(),
            ),
            Written::packed("KiCad/SO4.kicad_mod", footprint("SO4", &four).as_bytes()),
            Written::packed("KiCad/SO4-L.kicad_mod", footprint("SO4-L", &four).as_bytes()),
            Written::packed("3D/SO4.step", b"no solid"),
        ];
        let file = self.0.join("AMP4.zip");
        fs::write(&file, zip(&files)).unwrap();
        file
    }
}

fn import(view: &Entity<Workspace>, project: &Project, cx: &mut VisualTestContext) {
    let file = project.zip();
    click("import part", cx);
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![file]));
    cx.run_until_parked();
    assert!(is_shown("import", cx));
    assert_eq!(on_show(view, cx).as_deref(), Some("R"));
}

#[gpui::test]
fn a_part_from_a_zip_is_looked_at_and_then_kept(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    cx.simulate_keystrokes("p c");
    cx.run_until_parked();
    import(&view, &project, cx);
    assert!(!is_shown("star part", cx) && !is_shown("place part", cx));
    // The zip holds two symbols and two footprints.
    click("part symbol", cx);
    click("choice AMP4", cx);
    assert_eq!(on_show(&view, cx).as_deref(), Some("AMP4"));
    click("part footprint", cx);
    click("choice SO4-L", cx);
    view.read_with(cx, |this, _| {
        let part = this.parts.part.as_ref().unwrap();
        assert_eq!(part.footprint.as_deref(), Some("My_parts:SO4-L"));
        assert_eq!(&*part.description, "Amplifier, from a zip");
        assert!(part.checks.iter().any(|check| check.text.contains("Pin 5")));
    });
    assert!(
        !project.0.join("own/symbols").exists(),
        "it was added before anybody said so"
    );
    click("keep import", cx);
    assert!(!is_shown("import", cx));
    // It is on the shelf of the user's own parts now, and chosen.
    assert!(is_shown("part AMP4", cx) && !is_shown("part R", cx));
    view.read_with(cx, |this, _| {
        let part = this.parts.part.as_ref().unwrap();
        assert_eq!(
            (&*part.id, part.footprint.as_deref()),
            ("My_parts:AMP4", Some("My_parts:SO4-L"))
        );
    });
    assert!(project.0.join("own/3dmodels/My_parts.3dshapes/SO4.step").is_file());
    // Without a list of KiCad's there is nothing to ask.
    assert!(!is_shown("in kicad", cx));
}

#[gpui::test]
fn nothing_is_replaced_without_asking(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    cx.simulate_keystrokes("p c");
    cx.run_until_parked();
    import(&view, &project, cx);
    click("keep import", cx);
    let file = project.0.join("own/symbols/My_parts.kicad_sym");
    let first = fs::read_to_string(&file).unwrap();
    import(&view, &project, cx);
    click("keep import", cx);
    view.read_with(cx, |this, _| {
        let import = this.parts.import.as_ref().unwrap();
        assert_eq!(import.taken, ["the symbol R"]);
    });
    // Away with it.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!is_shown("import", cx) && is_shown("parts window", cx));
    assert_eq!(fs::read_to_string(&file).unwrap(), first);
    import(&view, &project, cx);
    click("keep import", cx);
    click("keep import", cx);
    assert!(!is_shown("import", cx) && is_shown("part R", cx));
}

#[gpui::test]
fn kicads_lists_are_only_changed_after_a_yes(cx: &mut TestAppContext) {
    let project = Project::new();
    project.write("settings/sym-lib-table", TABLE);
    project.write("settings/fp-lib-table", &TABLE.replace("sym", "fp"));
    let (view, cx) = project.window(cx);
    cx.simulate_keystrokes("p c");
    cx.run_until_parked();
    let list = || fs::read_to_string(project.0.join("settings/sym-lib-table")).unwrap();
    import(&view, &project, cx);
    click("keep import", cx);
    assert!(is_shown("in kicad", cx));
    click("not in kicad", cx);
    assert!(!is_shown("in kicad", cx));
    assert_eq!(list(), TABLE);
    import(&view, &project, cx);
    click("keep import", cx);
    click("keep import", cx);
    click("in kicad", cx);
    assert!(list().contains("My_parts.kicad_sym"));
    assert_eq!(
        fs::read_to_string(project.0.join("settings/sym-lib-table-bak")).unwrap(),
        TABLE
    );
}

#[gpui::test]
fn a_zip_can_be_dropped_and_a_bad_one_changes_nothing(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    let drop = |file: std::path::PathBuf, cx: &mut VisualTestContext| {
        let position = gpui::point(gpui::px(400.), gpui::px(300.));
        let paths = ExternalPaths([file].into_iter().collect());
        cx.simulate_event(gpui::FileDropEvent::Entered { position, paths });
        cx.simulate_event(gpui::FileDropEvent::Submit { position });
        cx.run_until_parked();
    };
    // The libraries are only read once the browser opens, and must not take its place.
    drop(project.zip(), cx);
    assert!(is_shown("import", cx));
    click("leave import", cx);
    let bad = project.0.join("bad.zip");
    fs::write(&bad, zip(&[Written::plain("../../a.kicad_sym", b"")])).unwrap();
    drop(bad, cx);
    assert!(is_shown("parts window", cx) && !is_shown("import", cx));
    assert!(is_shown("part R", cx));
    drop(project.zip(), cx);
    assert!(is_shown("import", cx));
    // Another part in the list leaves it.
    let _ = place_of("part AMP4", cx);
    click("part AMP4", cx);
    assert!(!is_shown("import", cx));
    assert_eq!(on_show(&view, cx).as_deref(), Some("AMP4"));
}
