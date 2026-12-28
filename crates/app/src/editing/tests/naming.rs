//! Names of parts placed on the silkscreen, for the selected parts or for all.

use super::{copper_jobs::press, *};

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
    assert_eq!(said(&view, cx), "Placed 1 reference.");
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
    assert_eq!(said(&view, cx), "The silkscreen is clear already.");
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

/// The texts on the silkscreen that are ours, in the file.
fn ours(board: &Board) -> Vec<(String, i64)> {
    let its = |src: &u32| board.texts.iter().find(|text| text.src == Some(*src));
    let texts = board.markings.keys().filter_map(its);
    texts.map(|text| (text.text.to_string(), text.style.size.1)).collect()
}

#[gpui::test]
fn the_silkscreen_is_marked_up_with_what_is_typed_and_known_again(cx: &mut TestAppContext) {
    let file = with_names_on_pads();
    let (view, cx) = window(&file, cx);
    let on_board =
        |view: &Entity<Workspace>, cx: &VisualTestContext| view.read_with(cx, |this, _| ours(&this.design.board));
    run(&view, cx, "silkscreen");
    // It has the name of its net until somebody says it better.
    view.read_with(cx, |this, _| {
        assert_eq!(this.silkscreen.texts().collect::<Vec<_>>(), [("J1", "OUT")])
    });
    press(cx, "silk text J1");
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("5 V IN / 2 A max");
    // The name of the board isn't wanted, and the references stay as they are.
    press(cx, "silk board");
    press(cx, "silk references");
    let before = names(&view, cx);
    press(cx, "silkscreennow");
    cx.run_until_parked();
    assert_eq!(on_board(&view, cx), [("5 V IN\n2 A max".to_owned(), mm(1.2))]);
    assert_eq!((said(&view, cx).as_str(), names(&view, cx)), ("Placed 1 text.", before));
    run(&view, cx, "save");
    assert_eq!(ours(&file.board()).len(), 1);

    // What is written is offered the next time, and an empty box takes it away.
    run(&view, cx, "silkscreen");
    view.read_with(cx, |this, _| {
        let shown: Vec<_> = this.silkscreen.texts().collect();
        assert_eq!(shown, [("J1", "5 V IN\n2 A max")]);
    });
    press(cx, "silk text J1");
    cx.simulate_keystrokes("cmd-a backspace");
    press(cx, "silkscreennow");
    cx.run_until_parked();
    assert!(on_board(&view, cx).is_empty());
    run(&view, cx, "undo");
    assert_eq!(on_board(&view, cx).len(), 1);

    // What was typed for a kind that isn't ticked any more isn't written.
    run(&view, cx, "silkscreen");
    press(cx, "silk text J1");
    cx.simulate_input("12 V");
    press(cx, "silk functions");
    press(cx, "silk references");
    press(cx, "silkscreennow");
    cx.run_until_parked();
    assert_ne!(names(&view, cx), before);
    assert_eq!(on_board(&view, cx), [("5 V IN\n2 A max".to_owned(), mm(1.2))]);
}

#[gpui::test]
fn marking_up_goes_by_the_selection_and_needs_something_to_do(cx: &mut TestAppContext) {
    let file = with_names_on_pads();
    let (view, cx) = window(&file, cx);
    view.update(cx, |this, cx| {
        this.select(Selection::of([Item::Footprint(0)]), false, cx)
    });
    let before = names(&view, cx);
    run(&view, cx, "silkscreen");
    assert!(cx.debug_bounds("silk text J1").is_none(), "only R1 is selected");
    for kind in ["references", "functions", "pins", "polarity", "warnings", "board"] {
        press(cx, Box::leak(format!("silk {kind}").into_boxed_str()));
    }
    press(cx, "silkscreennow");
    assert_eq!(said(&view, cx), "Tick what to place.");
    press(cx, "silk references");
    press(cx, "silkscreennow");
    cx.run_until_parked();
    let after = names(&view, cx);
    assert!(after[0] != before[0] && after[1] == before[1], "{after:?}");
}

#[test]
fn the_height_of_the_texts_has_bounds() {
    let mut chosen = crate::silkscreen::Silkscreen::default();
    assert!(chosen.set_height(mm(0.5)).is_ok() && chosen.set_height(mm(0.49)).is_err());
    assert!(chosen.set_height(mm(5.0)).is_ok() && chosen.set_height(mm(5.01)).is_err());
    assert_eq!(chosen.height, Some(mm(5.0)));
}
