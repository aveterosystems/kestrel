//! Names of parts placed on the silkscreen, for the selected parts or for all.

use super::*;

/// Where the texts of the names of R1 and J1 are, in their parts.
fn names(view: &Entity<Workspace>, cx: &VisualTestContext) -> [Point; 2] {
    view.read_with(cx, |this, _| {
        [0, 1].map(|part: usize| {
            let name = &this.design.board.footprints[part].properties[0];
            name.text.as_ref().unwrap().at
        })
    })
}

/// The small board with both names in the middle of their parts, where the pads are.
fn with_names_on_pads() -> Copy {
    let file = Copy::new();
    let text = file.text();
    let text = text
        .replace("(at 0 -1.43 0)", "(at 0 0 0)")
        .replace("(at 0 -2 90)", "(at 0 0 90)");
    fs::write(file.path(), text).unwrap();
    file
}

#[gpui::test]
fn the_names_of_selected_parts_are_placed_and_of_all_without_a_selection(cx: &mut TestAppContext) {
    let file = with_names_on_pads();
    let (view, cx) = window(&file, cx);
    let before = names(&view, cx);
    // J1 is locked, so only R1 is placed when nobody asks for J1.
    run(&view, cx, "names");
    assert_eq!(said(&view, cx), "Placed 1 name.");
    let after = names(&view, cx);
    assert!(after[0] != before[0] && after[1] == before[1], "{after:?}");
    run(&view, cx, "undo");
    assert_eq!(names(&view, cx), before);

    view.update(cx, |this, cx| {
        this.select(Selection::of([Item::Footprint(1)]), false, cx)
    });
    run(&view, cx, "names");
    let after = names(&view, cx);
    assert!(after[0] == before[0] && after[1] != before[1], "{after:?}");
    run(&view, cx, "names");
    assert_eq!(said(&view, cx), "The names are clear already.");
    run(&view, cx, "save");
    assert_eq!(
        file.board().footprints[1].properties[0].text.as_ref().unwrap().at,
        after[1]
    );
}

#[gpui::test]
fn names_can_t_be_placed_from_the_schematic(cx: &mut TestAppContext) {
    let file = with_names_on_pads();
    let (view, cx) = window(&file, cx);
    let before = names(&view, cx);
    view.update(cx, |this, _| this.view = View::Schematic);
    run(&view, cx, "names");
    assert_eq!(names(&view, cx), before);
}
