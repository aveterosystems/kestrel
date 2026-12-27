//! Finding texts on the sheets, and replacing them.

use super::*;

fn found(view: &Entity<Workspace>, cx: &VisualTestContext) -> (usize, String) {
    let sheet = view.read_with(cx, |this, _| this.sheet);
    (
        sheet,
        view.read_with(cx, |this, cx| this.how_many_texts(cx)).to_string(),
    )
}

fn values(view: &Entity<Workspace>) -> impl Fn(&VisualTestContext) -> Vec<String> + '_ {
    |cx| {
        view.read_with(cx, |this, _| {
            let sheets = this.design.schematic.sheets.iter();
            let symbols = sheets.flat_map(|s| s.symbols.iter());
            let values = symbols.filter_map(|s| ecad_nets::property(&s.properties, "Value"));
            values.map(str::to_owned).collect()
        })
    }
}

#[gpui::test]
fn enter_goes_from_one_to_the_next_over_the_sheets(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    press(cx, "ctrl-f");
    cx.simulate_input("in");
    assert_eq!(found(&view, cx), (0, "2 found".into()));
    let marks = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.found_text_marks().len());
    assert_eq!(marks(cx), 1, "one is on the other sheet");
    press(cx, "enter");
    assert_eq!(found(&view, cx), (0, "1 of 2".into()));
    assert_eq!(selected(&view, cx), [Item::SheetPin(0, 0)]);
    press(cx, "enter");
    assert_eq!(found(&view, cx), (1, "2 of 2".into()));
    assert_eq!(selected(&view, cx), [Item::Label(0)]);
    press(cx, "enter");
    assert_eq!(found(&view, cx), (0, "1 of 2".into()), "and round again");
    press(cx, "shift-enter");
    assert_eq!(found(&view, cx).0, 1);
    press(cx, "f3");
    assert_eq!(found(&view, cx).0, 0);
    // Other words, on this sheet alone.
    click_on(cx, "find-sheets");
    click_on(cx, "line This sheet");
    assert_eq!(found(&view, cx).1, "1 of 1");
    press(cx, "escape");
    assert_eq!((marks(cx), found(&view, cx).1), (0, "None".into()));
    // The bar is gone and the keys are for the drawing again, but the words are kept.
    press(cx, "p w");
    view.read_with(cx, |this, _| assert_eq!(this.tool, "wire"));
    press(cx, "escape");
    press(cx, "shift-f3");
    assert_eq!(found(&view, cx).1, "1 of 1");
}

#[gpui::test]
fn all_are_replaced_on_every_sheet_and_come_back_in_one_step(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let before = joined(&view, cx, "MID");
    assert_eq!(before, ["C1.1", "R1.2", "R2.1"]);
    press(cx, "ctrl-h");
    cx.simulate_input("IN");
    click_on(cx, "way Aa");
    click_on(cx, "replace-all");
    assert_eq!(said(&view, cx), "A label needs a name.");
    assert_eq!(steps(&view, cx), 0);
    press(cx, "tab");
    cx.simulate_input("SIG");
    click_on(cx, "replace-all");
    assert_eq!(said(&view, cx), "Replaced 2 texts.");
    assert_eq!(found(&view, cx).1, "None");
    all_has_caught_up(&view, cx);
    assert_eq!(joined(&view, cx, "MID"), before);
    assert_eq!(steps(&view, cx), 1);
    run(&view, cx, "undo");
    assert_eq!(found(&view, cx).1, "2 found");
    click_on(cx, "replace-all");
    run(&view, cx, "save");
    let saved = project.saved();
    assert_eq!(&*saved.sheets[0].children[0].pins[0].text, "SIG");
    assert_eq!(&*saved.sheets[1].labels[0].text, "SIG");
}

#[gpui::test]
fn one_at_a_time_goes_on_although_the_new_text_fits_too(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let values = values(&view);
    press(cx, "ctrl-h");
    cx.simulate_input("10");
    press(cx, "tab");
    cx.simulate_input("100");
    // The first press only goes there.
    press(cx, "enter");
    assert_eq!((found(&view, cx), steps(&view, cx)), ((0, "1 of 2".into()), 0));
    press(cx, "enter");
    assert_eq!(values(cx), ["100k", "22k", "+5V", "GND", "100n", "GND"]);
    assert_eq!(found(&view, cx), (1, "2 of 2".into()));
    // This one is passed over.
    press(cx, "f3");
    assert_eq!(found(&view, cx), (0, "1 of 2".into()));
    // A net name is what a power symbol says, and no value of a part.
    click_on(cx, "find-texts");
    click_on(cx, "line Net names");
    assert_eq!(found(&view, cx).1, "None");
}

#[gpui::test]
fn a_locked_text_says_why_it_stays(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    view.update(cx, |this, cx| {
        let label = ecad_edit::schematic::SheetItem {
            sheet: 0,
            item: Item::Label(0),
        };
        let lock = ecad_edit::schematic::Command::Lock {
            items: vec![label],
            locked: true,
        };
        this.draft(&lock, cx);
    });
    press(cx, "ctrl-h");
    cx.simulate_input("mid");
    click_on(cx, "replace-one");
    click_on(cx, "replace-one");
    assert_eq!(said(&view, cx), "That text is locked or in a table, so it stayed.");
    click_on(cx, "replace-all");
    assert_eq!(said(&view, cx), "Everything found is locked or in a table.");
}
