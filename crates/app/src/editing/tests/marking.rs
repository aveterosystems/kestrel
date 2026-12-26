//! Marking parts on the board: not to be placed, not in the parts list, not in the position files.

use super::*;
use crate::drafting::{Mark, Marked};

#[gpui::test]
fn parts_are_marked_on_the_board_and_in_its_file(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = file.text();
    let state = |cx: &VisualTestContext, mark| view.read_with(cx, |this, _| this.has_mark(mark));
    let flags = |board: &Board| {
        let part = board.footprints.iter().find(|f| f.reference() == "R1").unwrap();
        [
            part.flags.do_not_fit,
            part.flags.not_in_bom,
            part.flags.not_in_positions,
        ]
    };
    click(&view, cx, 110., 100.);
    for (id, words) in [
        ("dnp", "R1 is set to do not place."),
        ("nobom", "R1 is excluded from the BOM."),
        ("nopos", "R1 is excluded from position files."),
    ] {
        run(&view, cx, id);
        assert_eq!(said(&view, cx), words);
        assert!(view.read_with(cx, |this, _| this.is_ticked(id)));
    }
    assert_eq!(state(cx, Mark::NotOnBoard), Marked::Nothing);
    all_has_caught_up(&view, cx);
    cx.simulate_keystrokes("ctrl-s");
    cx.run_until_parked();
    assert_eq!(flags(&file.board()), [true; 3]);
    run(&view, cx, "nobom");
    assert_eq!(said(&view, cx), "R1 is included in the BOM.");
    cx.simulate_keystrokes("ctrl-z ctrl-z ctrl-z ctrl-z ctrl-s");
    cx.run_until_parked();
    assert_eq!(file.text(), before);
}

#[gpui::test]
fn some_marked_become_all_marked_and_only_parts_can_be(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    let pick = |cx: &mut VisualTestContext, what: Selection| {
        view.update(cx, |this, cx| {
            this.set_view(View::Board, cx);
            this.select(what, false, cx);
        });
        cx.run_until_parked();
    };
    let state = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.has_mark(Mark::DoNotPlace));
    pick(cx, Selection::Parts(vec![0]));
    run(&view, cx, "dnp");
    let otherwise = " is set to do not place. The schematic differs and will change it back on the next update.";
    assert!(said(&view, cx).ends_with(otherwise), "{}", said(&view, cx));
    pick(cx, Selection::Parts(vec![0, 1]));
    assert_eq!(state(cx), Marked::Some);
    run(&view, cx, "dnp");
    assert_eq!(state(cx), Marked::Yes);
    run(&view, cx, "dnp");
    assert_eq!(state(cx), Marked::No);
    // Now both sides say the same.
    assert_eq!(said(&view, cx), "2 parts are set to be placed.");
    view.update_in(cx, |this, window, cx| {
        this.select(Selection::Parts(vec![0]), false, cx);
        this.set_view(View::Schematic, cx);
        this.run("dnp", window, cx);
    });
    cx.run_until_parked();
    pick(cx, Selection::Parts(vec![0, 1]));
    run(&view, cx, "dnp");
    let some = "2 parts are set to do not place. Some differ in the schematic and will change back on the next update.";
    assert_eq!(said(&view, cx), some);
    pick(cx, Selection::Tracks(vec![0]));
    run(&view, cx, "dnp");
    assert_eq!(said(&view, cx), "Select a part on the board first.");
}
