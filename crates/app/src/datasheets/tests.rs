//! What someone can do about datasheets with the assistant switched off. No test uses the web: what isn't kept is at an
//! address of this computer, which is refused.

use std::{path::PathBuf, sync::Arc, time::Duration};

use gpui::{Entity, TestAppContext, VisualTestContext};

use super::{Getting, search::Finds};
use crate::{
    assistant::documents::{
        Documents,
        tests::{Folder, PAGES},
    },
    layout::TableTab,
    overlays::OverlayContent,
    parts::tests::Project,
    workspace::{Selection, Workspace},
};

const ADDRESS: &str = "http://127.0.0.1:9/regulator.pdf";

/// A board with a chip that names its datasheet, one that names none, and a resistor.
fn board() -> String {
    let part = |reference: &str, value: &str, sheet: &str, at: usize| {
        format!(
            r#"(footprint "Small:SO4" (layer "F.Cu") (uuid "f{at}") (at {at}0 10) (attr smd)
            (property "Reference" "{reference}" (at 0 -1 0) (layer "F.SilkS") (uuid "a{at}"))
            (property "Value" "{value}" (at 0 1 0) (layer "F.Fab") (uuid "b{at}"))
            (property "Datasheet" "{sheet}" (at 0 1 0) (layer "F.Fab") (uuid "d{at}"))
            (pad "1" smd rect (at -1 0) (size 1 1) (layers "F.Cu" "F.Mask") (uuid "c{at}")))"#
        )
    };
    format!(
        r#"(kicad_pcb (version 20260206) (generator "pcbnew")
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (13 "F.Paste" user) (5 "F.SilkS" user)
            (35 "F.Fab" user) (31 "F.CrtYd" user) (25 "Edge.Cuts" user))
        {} {} {})"#,
        part("U1", "TPS1", ADDRESS, 1),
        part("U2", "Other", "", 2),
        part("R1", "1k", "", 3),
    )
}

fn window<'a>(
    folder: &Folder,
    project: &Project,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    project.write("t.kicad_pcb", &board());
    let (view, cx) = project.window(cx);
    view.update(cx, |this, _| {
        assert!(!this.settings.assistant);
        this.assistant.documents = Arc::new(Documents::new(Some(folder.shelf()), false));
    });
    cx.executor().allow_parking();
    (view, cx)
}

fn choose(view: &Entity<Workspace>, reference: &str, cx: &mut VisualTestContext) {
    view.update(cx, |this, cx| {
        let part = this.design.facts.part_of[reference];
        this.selection = Selection::Parts(vec![part]);
        cx.notify();
    });
}

/// Waits for work in the background.
fn wait(view: &Entity<Workspace>, cx: &mut VisualTestContext, is_done: impl Fn(&Workspace) -> bool) {
    for _ in 0..400 {
        cx.run_until_parked();
        if view.read_with(cx, |this, _| is_done(this)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("this takes too long");
}

fn run(view: &Entity<Workspace>, command: &'static str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| view.update(cx, |this, cx| this.run(command, window, cx)));
    cx.run_until_parked();
}

fn look_for(view: &Entity<Workspace>, words: &'static str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        view.update(cx, |this, cx| {
            this.inputs
                .document
                .update(cx, |input, cx| input.set_value(words, window, cx));
            this.search_document(cx);
        });
    });
}

fn is_missing(this: &mut Workspace) -> Vec<String> {
    this.list_parts();
    this.find_missing_datasheets();
    let lines = this.datasheets.missing.lines.iter();
    lines
        .flat_map(|line| this.bom.list.lines[*line].references.clone())
        .collect()
}

/// How many lines the parts list shows.
fn listed(this: &Workspace) -> usize {
    this.table(&this.design, TableTab::Parts).order(None, "").len()
}

#[gpui::test]
fn a_datasheet_is_added_opened_and_searched_by_hand(cx: &mut TestAppContext) {
    let (folder, project) = (Folder::new("by-hand"), Project::new());
    let (view, cx) = window(&folder, &project, cx);
    let file: PathBuf = folder.file("some.pdf", &PAGES);
    choose(&view, "U1", cx);
    view.update(cx, |this, cx| this.take_document(file, cx));
    wait(&view, cx, |this| this.assistant.documents.has(ADDRESS));
    wait(&view, cx, |this| this.toast.is_some());
    view.read_with(cx, |this, _| {
        let said = &this.toast.as_ref().unwrap().text;
        assert!(said.starts_with("Kept as the TPS1 datasheet."), "{said}");
        assert!(said.contains("don't name the part"), "{said}");
    });

    run(&view, "datasheet", cx);
    view.read_with(cx, |this, _| {
        assert!(
            this.overlay
                .as_ref()
                .is_some_and(|open| matches!(open.what, OverlayContent::Page))
        );
    });
    look_for(&view, "absolute maximum ratings", cx);
    let is_found = |this: &Workspace| {
        let shown = this.datasheets.page.as_ref().unwrap();
        matches!(&shown.finds, Some(Finds::Pages(pages)) if pages.contains(&3))
    };
    wait(&view, cx, is_found);
    look_for(&view, "ethernet", cx);
    wait(&view, cx, |this| {
        let shown = this.datasheets.page.as_ref().unwrap();
        matches!(&shown.finds, Some(Finds::Nothing(why)) if why == "Nothing on “ethernet”.")
    });
}

#[gpui::test]
fn a_datasheet_that_cannot_be_got_says_why(cx: &mut TestAppContext) {
    let (folder, project) = (Folder::new("refused"), Project::new());
    let (view, cx) = window(&folder, &project, cx);
    choose(&view, "U1", cx);
    run(&view, "datasheet", cx);
    wait(&view, cx, |this| {
        matches!(this.datasheets.getting.get(ADDRESS), Some(Getting::Failed { .. }))
    });
    view.update(cx, |this, _| {
        assert!(this.overlay.is_none() && this.toast.is_some());
        assert!(this.why_no_datasheet("datasheet").is_none());
    });
    choose(&view, "U2", cx);
    view.update(cx, |this, _| {
        let why = this.why_no_datasheet("datasheet");
        assert_eq!(why.as_deref(), Some("The part names none. Add a PDF."));
        assert!(this.why_no_datasheet("adddatasheet").is_none());
        this.selection = Selection::Nothing;
        assert_eq!(
            this.why_no_datasheet("adddatasheet").as_deref(),
            Some("Select one part first.")
        );
    });
}

#[gpui::test]
fn the_parts_list_shows_which_have_none(cx: &mut TestAppContext) {
    let (folder, project) = (Folder::new("missing"), Project::new());
    let (view, cx) = window(&folder, &project, cx);
    assert_eq!(view.update(cx, |this, _| is_missing(this)), ["U1", "U2"]);
    run(&view, "nodatasheet", cx);
    view.read_with(cx, |this, _| assert_eq!(listed(this), 2));
    let file = folder.file("a.pdf", &PAGES);
    for (reference, left) in [("U1", vec!["U2"]), ("U2", vec![])] {
        choose(&view, reference, cx);
        view.update(cx, |this, cx| {
            this.toast = None;
            this.take_document(file.clone(), cx);
        });
        wait(&view, cx, |this| this.toast.is_some());
        assert_eq!(view.update(cx, |this, _| is_missing(this)), left);
    }
    // The last one is there, so the whole list is back.
    view.read_with(cx, |this, _| assert_eq!(listed(this), 3));
}
