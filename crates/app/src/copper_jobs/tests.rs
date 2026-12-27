//! Matching the lengths of nets in the popover, with clicks and keys.

use ecad_edit::Item;
use ecad_model::NetId;
use gpui::{TestAppContext, VisualTestContext};

use crate::{
    editing::boxes::Figure,
    net_classes::tests::{BOARD, DDR, GND, Project, press, run, said},
    workspace::{Selection, tests::ALL},
};

#[gpui::test]
fn nets_are_made_as_long_as_the_longest_or_as_typed(cx: &mut TestAppContext) {
    // GND is 25 mm long, and the memory line 21 mm.
    let project = Project::of(&BOARD.replacen("(end 30 25)", "(end 26 25)", 1));
    let (view, cx) = project.window(cx);
    let length = |cx: &VisualTestContext, net: NetId| view.read_with(cx, |this, _| this.net_length(net)).unwrap();
    assert_eq!((length(cx, GND), length(cx, DDR)), (25e6, 21e6));
    run(&view, cx, "matchlengths");
    assert!(cx.debug_bounds("matchnow").is_none(), "nothing is selected");
    cx.simulate_keystrokes("escape");
    let both = Selection::of([Item::Track(1), Item::Track(2)]);
    view.update(cx, |this, cx| this.select(both.clone(), false, cx));
    run(&view, cx, "matchlengths");
    press(cx, "matchnow");
    assert!(
        (length(cx, DDR) - 25e6).abs() <= 0.1e6,
        "{} {}",
        length(cx, DDR),
        said(&view, cx)
    );
    assert_eq!(length(cx, GND), 25e6);
    let nets = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.nets_selected());
    assert_eq!(nets(cx), [GND, DDR], "the same nets stay selected");
    run(&view, cx, "undo");
    assert_eq!(length(cx, DDR), 21e6, "one step");

    // A length and a tolerance of their own.
    view.update(cx, |this, cx| this.select(both, false, cx));
    run(&view, cx, "matchlengths");
    for (figure, words) in [(Figure::MatchLength, "30"), (Figure::MatchWithin, "0.02")] {
        view.update_in(cx, |this, window, cx| this.focus_figure(figure, window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes(ALL);
        cx.simulate_input(words);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
    }
    press(cx, "matchnow");
    for net in [GND, DDR] {
        assert!(
            (length(cx, net) - 30e6).abs() <= 0.02e6,
            "{} {}",
            length(cx, net),
            said(&view, cx)
        );
    }
}
