//! What things say, changed in the panel beside the drawing.

use super::*;
use crate::drafting::{Mark, Marked, Word};

/// The fields of a symbol on the sheet on show, with whether they are drawn.
fn field(view: &Entity<Workspace>, cx: &VisualTestContext, symbol: usize, name: &str) -> Option<(String, bool)> {
    let sheet = sheet(view, cx);
    let found = sheet.symbols[symbol]
        .properties
        .iter()
        .find(|field| &*field.name == name)?;
    Some((found.text.text.to_string(), found.text.visible))
}

/// As in any table of figures, so nobody ends up with a 3 in the middle of what was there.
#[gpui::test]
fn what_is_typed_takes_the_place_of_what_is_there(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 50.8));
    let value = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        view.read_with(cx, |this, cx| {
            let state = this.drafting.boxes.state(&Word::Field("Value".into()));
            state.read(cx).value().to_string()
        })
    };
    click_on(cx, "box Value");
    cx.simulate_input("4k7");
    assert_eq!(value(cx), "4k7");
    press(cx, "enter");
    cx.simulate_input("22k");
    assert_eq!(value(cx), "22k");
    press(cx, "enter");
    // The next click puts the caret where it is.
    let place = cx.debug_bounds("box Value").unwrap();
    cx.simulate_click(place.center(), NONE);
    cx.simulate_input("5");
    assert_eq!(value(cx), "22k5");
    press(cx, "enter");
    // A hand that moves a little while it clicks still takes all of it.
    click_on(cx, "box Reference");
    let from = point(place.left() + px(12.), place.center().y);
    cx.simulate_mouse_down(from, LEFT, NONE);
    cx.run_until_parked();
    cx.simulate_mouse_move(from + point(px(6.), px(0.)), LEFT, NONE);
    cx.simulate_mouse_up(from + point(px(6.), px(0.)), LEFT, NONE);
    cx.simulate_input("1k");
    assert_eq!(value(cx), "1k");
}

#[gpui::test]
fn a_part_says_what_is_typed(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 50.8));
    fill(cx, "box Reference", "R7");
    assert_eq!(place_of(&view, cx, "R7"), (50.8, 50.8));
    fill(cx, "box Value", "4k7");
    assert_eq!(field(&view, cx, 0, "Value").unwrap().0, "4k7");
    fill(cx, "box Footprint", "Resistor_SMD:R_0603_1608Metric");
    let after = field(&view, cx, 0, "Footprint").unwrap();
    assert_eq!(after.0, "Resistor_SMD:R_0603_1608Metric");
    // What cannot be is said, and changes nothing.
    fill(cx, "box Reference", "");
    assert_eq!(place_of(&view, cx, "R7"), (50.8, 50.8));
    assert_eq!(steps(&view, cx), 3);
    run(&view, cx, "undo");
    run(&view, cx, "undo");
    assert_eq!(field(&view, cx, 0, "Value").unwrap().0, "10k");
    run(&view, cx, "undo");
    assert_eq!(place_of(&view, cx, "R1"), (50.8, 50.8));
}

#[gpui::test]
fn fields_can_be_added_shown_and_taken_away(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 50.8));
    click_on(cx, "add other");
    enter(cx, "Supplier");
    // A name alone is no change yet, and the keyboard is where its words go.
    assert_eq!((field(&view, cx, 0, "Supplier"), steps(&view, cx)), (None, 0));
    enter(cx, "Any");
    let was = field(&view, cx, 0, "Supplier").unwrap();
    assert_eq!((was.0.as_str(), steps(&view, cx)), ("Any", 1));
    click_on(cx, "show Supplier");
    assert_eq!(field(&view, cx, 0, "Supplier").unwrap().1, !was.1);
    click_on(cx, "remove Supplier");
    assert_eq!(field(&view, cx, 0, "Supplier"), None);
    run(&view, cx, "save");
    assert!(
        project.saved().sheets[0].symbols[0]
            .properties
            .iter()
            .all(|f| &*f.name != "Supplier")
    );
}

#[gpui::test]
fn a_part_under_another_reference_stays_selected(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    // As it is when it was selected in a list, and not on the sheet.
    view.update(cx, |this, cx| {
        let part = this.design.facts.part_of["R1"];
        this.select(Selection::Parts(vec![part]), false, cx);
    });
    fill(cx, "box Reference", "R70");
    assert_eq!(selected(&view, cx), [Item::Symbol(0)]);
    fill(cx, "box Value", "1k");
    assert_eq!(field(&view, cx, 0, "Value").unwrap().0, "1k");
}

/// The box is there all along, though what belongs together is worked out again in the background.
#[gpui::test]
fn the_box_of_a_part_from_a_list_keeps_the_keyboard(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    view.update(cx, |this, cx| {
        let part = this.design.facts.part_of["R1"];
        this.select(Selection::Parts(vec![part]), false, cx);
    });
    click_on(cx, "box Value");
    for words in ["1k", "2k"] {
        cx.simulate_input(words);
        press(cx, "enter");
        assert_eq!(field(&view, cx, 0, "Value").unwrap().0, words);
    }
}

#[gpui::test]
fn an_empty_field_is_offered_and_not_listed(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 50.8));
    click_on(cx, "add Datasheet");
    enter(cx, "https://example.com");
    assert_eq!(field(&view, cx, 0, "Datasheet").unwrap().0, "https://example.com");
    // Emptied it stays where it is, until something else is selected.
    fill(cx, "box Datasheet", "");
    assert!(cx.debug_bounds("box Datasheet").is_some() && cx.debug_bounds("add Datasheet").is_none());
    click(&view, cx, (50.8, 66.04));
    click(&view, cx, (50.8, 50.8));
    assert!(cx.debug_bounds("box Datasheet").is_none() && cx.debug_bounds("add Datasheet").is_some());
}

#[gpui::test]
fn a_new_field_needs_a_name_of_its_own(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 50.8));
    click_on(cx, "add other");
    enter(cx, "Value");
    let why = view.read_with(cx, |this, _| {
        this.drafting.boxes.wrong(&Word::NewField).map(str::to_owned)
    });
    assert_eq!(why.as_deref(), Some("A field called Value already exists."));
    assert_eq!(steps(&view, cx), 0);
}

#[gpui::test]
fn several_parts_change_together(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 50.8));
    click_with(&view, cx, (50.8, 66.04), SHIFT);
    let values = |cx: &VisualTestContext| [0, 1].map(|n| field(&view, cx, n, "Value").unwrap().0);
    // They differ, so what they say is listed, and one click gives it to both.
    click_on(cx, "box Value");
    click_on(cx, "value 1");
    assert_eq!((values(cx), steps(&view, cx)), (["22k", "22k"].map(String::from), 1));
    run(&view, cx, "undo");
    assert_eq!(values(cx), ["10k", "22k"]);
    // Values that differ can still be hidden together.
    click_on(cx, "box Value");
    click_on(cx, "show Value");
    assert!((0..2).all(|n| !field(&view, cx, n, "Value").unwrap().1));
    run(&view, cx, "undo");
    click_on(cx, "another value");
    enter(cx, "1k");
    assert_eq!(values(cx), ["1k", "1k"]);
    click_on(cx, "include Assembly");
    let parts = |cx: &VisualTestContext| {
        sheet(&view, cx)
            .symbols
            .iter()
            .map(|s| s.do_not_fit)
            .collect::<Vec<_>>()
    };
    assert_eq!(parts(cx), [true, true, false, false]);
    assert_eq!(steps(&view, cx), 2);
    run(&view, cx, "undo");
    assert_eq!(parts(cx), [false; 4]);
}

#[gpui::test]
fn a_value_that_is_not_typed_after_all_leaves_the_list(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    // Only a window in front is told that a box was left.
    cx.update(|window, _| window.activate_window());
    click(&view, cx, (50.8, 50.8));
    click_with(&view, cx, (50.8, 66.04), SHIFT);
    click_on(cx, "box Value");
    click_on(cx, "another value");
    assert!(view.read_with(cx, |this, _| this.opened().fields.len() == 1));
    press(cx, "escape");
    assert!(view.read_with(cx, |this, _| this.opened().fields.is_empty()));
    assert_eq!(steps(&view, cx), 0);
}

#[gpui::test]
fn only_what_differs_is_called_mixed(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let empty = |cx: &VisualTestContext| {
        view.read_with(cx, |this, cx| {
            let (boxes, value) = (&this.drafting.boxes, Word::Field("Value".into()));
            let words = boxes.state(&value).read(cx).value().to_string();
            (words, boxes.placeholder(&value).to_owned())
        })
    };
    click(&view, cx, (50.8, 50.8));
    fill(cx, "box Value", "");
    assert_eq!(empty(cx), (String::new(), String::new()));
    click_with(&view, cx, (50.8, 66.04), SHIFT);
    click_on(cx, "box Value");
    click_on(cx, "another value");
    assert_eq!(empty(cx), (String::new(), "Mixed".to_owned()));
}

#[gpui::test]
fn labels_and_sheets_have_words_too(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    // The label stands on its wire, and its letters above that.
    click(&view, cx, (64.5, 57.6));
    assert!(matches!(selected(&view, cx)[..], [Item::Label(0)]));
    fill(cx, "box Text", "HALF");
    assert_eq!(&*sheet(&view, cx).labels[0].text, "HALF");
    assert_eq!(joined(&view, cx, "HALF"), ["C1.1", "R1.2", "R2.1"]);

    click(&view, cx, (114.3, 68.));
    assert!(matches!(selected(&view, cx)[..], [Item::Sheet(0)]));
    fill(cx, "box Name", "Filter");
    fill(cx, "box File", "filter.kicad_sch");
    let child = sheet(&view, cx).children[0].clone();
    assert_eq!((&*child.name, &*child.file), ("Filter", "filter.kicad_sch"));
    run(&view, cx, "save");
    let saved = project.saved();
    assert_eq!((saved.sheets.len(), &*saved.sheets[1].file), (2, "filter.kicad_sch"));
    assert!(
        project.0.join("below.kicad_sch").exists(),
        "nothing is taken away from the disk"
    );
}

#[gpui::test]
fn words_belong_to_what_was_selected_when_they_were_typed(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    // Only a window in front is told that a box was left.
    cx.update(|window, _| window.activate_window());
    click(&view, cx, (50.8, 50.8));
    click_on(cx, "box Value");
    press(cx, ALL);
    cx.simulate_input("4k7");
    // Going on to another part keeps what was typed for the first.
    click(&view, cx, (50.8, 66.04));
    let values = [0, 1].map(|n| field(&view, cx, n, "Value").unwrap().0);
    assert_eq!(values, ["4k7", "22k"]);
}

#[gpui::test]
fn a_box_keeps_its_keys_to_itself(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 50.8));
    click_on(cx, "box Value");
    press(cx, ALL);
    // That was about the words, and not about the sheet.
    assert_eq!(selected(&view, cx), [Item::Symbol(0)]);
    cx.simulate_input("p w");
    press(cx, "enter");
    assert_eq!(field(&view, cx, 0, "Value").unwrap().0, "p w");
    view.read_with(cx, |this, _| assert_eq!(this.tool, "select"));
}

#[gpui::test]
fn the_lines_of_a_text_stay_lines(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    cx.update(|window, _| window.activate_window());
    run(&view, cx, "note");
    click(&view, cx, (76.2, 66.04));
    enter(cx, "one");
    press(cx, "escape");
    let says = |cx: &VisualTestContext| sheet(&view, cx).texts[0].text.to_string();
    click(&view, cx, (77., 65.5));
    assert_eq!(selected(&view, cx), [Item::Text(0)]);
    fill(cx, "box Text", "one\\ntwo");
    assert_eq!(says(cx), "one\ntwo");
    // Only going in and out of the box is no change.
    let before = steps(&view, cx);
    click_on(cx, "box Text");
    click(&view, cx, (90., 50.));
    assert_eq!((says(cx).as_str(), steps(&view, cx)), ("one\ntwo", before));
}

#[gpui::test]
fn a_chip_that_differs_takes_all_in_first(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let listed = |cx: &VisualTestContext| [0, 1].map(|n| sheet(&view, cx).symbols[n].in_bom);
    let state = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.has_mark(Mark::NotInPartsList));
    click(&view, cx, (50.8, 50.8));
    run(&view, cx, "nobom");
    assert_eq!((listed(cx), state(cx)), ([false, true], Marked::Yes));
    click_with(&view, cx, (50.8, 66.04), SHIFT);
    assert_eq!(state(cx), Marked::Some);
    click_on(cx, "include Parts list");
    assert_eq!((listed(cx), state(cx)), ([true, true], Marked::No));
    assert_eq!(steps(&view, cx), 2);
    click_on(cx, "include Parts list");
    assert_eq!(listed(cx), [false, false]);
    run(&view, cx, "undo");
    run(&view, cx, "undo");
    assert_eq!(listed(cx), [false, true]);
}

#[gpui::test]
fn a_part_that_is_not_fitted_is_found_by_its_other_names(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    for words in ["DNP", "do not populate", "not fitted"] {
        click(&view, cx, (50.8, 50.8));
        run(&view, cx, "find");
        enter(cx, words);
        assert!(sheet(&view, cx).symbols[0].do_not_fit, "{words}");
        run(&view, cx, "undo");
        assert!(!sheet(&view, cx).symbols[0].do_not_fit);
    }
}
