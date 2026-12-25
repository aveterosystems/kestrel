//! Numbering the parts from the small window for it.

use super::*;
use crate::drafting::Reach;

fn references(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<String> {
    let all = symbols(view, cx).into_iter().map(|s| s.0);
    all.filter(|name| !name.starts_with('#')).collect()
}

#[gpui::test]
fn parts_lose_and_get_their_numbers(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    press(cx, "t a");
    click_on(cx, "clear");
    assert_eq!(references(&view, cx), ["R?", "R?"]);
    assert_eq!(said(&view, cx), "3 parts have another reference.");
    press(cx, "t a");
    view.read_with(cx, |this, _| assert_eq!(this.count_unnumbered(), (3, 3)));
    click_on(cx, "number");
    assert_eq!(references(&view, cx), ["R1", "R2"]);
    run(&view, cx, "undo");
    assert_eq!(references(&view, cx), ["R?", "R?"]);
    run(&view, cx, "undo");
    all_has_caught_up(&view, cx);
}

#[gpui::test]
fn only_what_is_asked_for_is_numbered_anew(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 66.04));
    view.update(cx, |this, cx| {
        let choices = &mut this.drafting.numbering;
        (choices.reach, choices.again) = (Reach::Selection, true);
        choices.count = ecad_edit::schematic::Count::HundredForEachPage;
        this.number_parts(cx);
    });
    cx.run_until_parked();
    assert_eq!(references(&view, cx), ["R1", "R101"]);
    assert_eq!(said(&view, cx), "1 part has another reference.");
}
