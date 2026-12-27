//! Part of a sheet saved as a block, and placed again.

use ecad_parts::OwnLibrary;

use super::*;
use crate::parts::places::Places;

/// A window whose blocks are in the project's own folder.
fn shown<'a>(project: &Project, cx: &'a mut TestAppContext) -> Window<'a> {
    let (view, cx) = window(project, cx);
    cx.update(|window, _| window.activate_window());
    view.update(cx, |this, _| {
        this.parts.places = Places {
            own: Some(OwnLibrary::in_folder(&project.0.join("own"))),
            ..Places::nowhere()
        };
    });
    // More than the parts, so that there is room for others.
    let page = ecad_model::Rect::around([Point::ZERO, Point::mm(297., 210.)]);
    view.update(cx, |this, cx| {
        this.move_view(DrawingId::Sheet, cx, |eye| eye.show(page))
    });
    (view, cx)
}

fn select(view: &Entity<Workspace>, cx: &mut VisualTestContext, items: &[Item]) {
    let items = items.iter().map(|&item| (0, item)).collect();
    view.update(cx, |this, cx| this.select(Selection::Drawn(items), false, cx));
}

fn block_file(project: &Project, name: &str, ending: &str) -> PathBuf {
    let library = project.0.join("own/blocks/My_blocks.kicad_blocks");
    library.join(format!("{name}.kicad_block/{name}.{ending}"))
}

/// Types into a box and leaves it, without Enter.
fn write(cx: &mut VisualTestContext, name: &'static str, words: &str) {
    click_on(cx, name);
    press(cx, ALL);
    cx.simulate_input(words);
    cx.run_until_parked();
}

#[gpui::test]
fn what_is_selected_becomes_a_block_and_is_placed_again(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = shown(&project, cx);
    run(&view, cx, "placeblock");
    assert!(said(&view, cx).starts_with("No blocks yet."), "{}", said(&view, cx));
    run(&view, cx, "saveblock");
    assert_eq!(said(&view, cx), "Select something in the schematic first.");

    // Both resistors, and the wire between them.
    select(
        &view,
        cx,
        &[Item::Symbol(0), Item::Symbol(1), Item::Wire(0), Item::Wire(1)],
    );
    run(&view, cx, "saveblock");
    write(cx, "block description", "Half of the supply");
    fill(cx, "block name", "a/b");
    assert!(!block_file(&project, "a", "kicad_sch").exists());
    fill(cx, "block name", "Divider");
    assert_eq!(said(&view, cx), "Saved Divider to My blocks.");
    assert!(block_file(&project, "Divider", "kicad_sch").is_file());
    assert!(
        !block_file(&project, "Divider", "kicad_pcb").exists(),
        "nothing is on a board"
    );
    assert_eq!(steps(&view, cx), 0);

    let before = symbols(&view, cx).len();
    run(&view, cx, "placeblock");
    click_on(cx, "block Divider");
    hover(&view, cx, (152.4, 101.6));
    click(&view, cx, (152.4, 101.6));
    let now = symbols(&view, cx);
    let names: Vec<&str> = now[before..].iter().map(|(name, ..)| &**name).collect();
    assert_eq!(names, ["R3", "R4"]);
    assert_eq!(steps(&view, cx), 1);
    all_has_caught_up(&view, cx);
    run(&view, cx, "undo");
    assert_eq!(symbols(&view, cx).len(), before);
}

#[gpui::test]
fn a_block_is_only_replaced_after_asking(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = shown(&project, cx);
    let count = |project: &Project| {
        let saved = ecad_kicad::load_schematic(&block_file(project, "Part", "kicad_sch"));
        saved.unwrap().schematic.sheets[0].symbols.len()
    };
    select(&view, cx, &[Item::Symbol(0)]);
    run(&view, cx, "saveblock");
    fill(cx, "block name", "Part");
    select(&view, cx, &[Item::Symbol(0), Item::Symbol(1)]);
    run(&view, cx, "saveblock");
    fill(cx, "block name", "Part");
    assert_eq!(count(&project), 1);
    // Under another name it would be new, so what was asked holds for that name alone.
    write(cx, "block name", "Other");
    write(cx, "block name", "Part");
    click_on(cx, "keepblock");
    assert_eq!(count(&project), 2);
}

#[gpui::test]
fn child_sheets_are_refused(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = shown(&project, cx);
    select(&view, cx, &[Item::Symbol(0), Item::Sheet(0)]);
    run(&view, cx, "saveblock");
    assert!(said(&view, cx).starts_with("Child sheets can't go in a block."));
}
