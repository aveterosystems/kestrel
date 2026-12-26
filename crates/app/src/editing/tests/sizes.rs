//! The sizes of one track or via in the panel, with what the rules allow for them.

use super::*;

fn press(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is on show"));
    cx.simulate_click(at.center(), NONE);
    cx.run_until_parked();
}

fn type_in(view: &Entity<Workspace>, cx: &mut VisualTestContext, figure: Figure, words: &str) {
    view.update_in(cx, |this, window, cx| {
        let state = this.editing.boxes.state(&figure);
        state.update(cx, |s, cx| {
            s.focus(window, cx);
            s.set_value("", window, cx);
        });
    });
    cx.run_until_parked();
    cx.simulate_input(words);
    cx.run_until_parked();
}

fn width(view: &Entity<Workspace>, cx: &VisualTestContext) -> i64 {
    view.read_with(cx, |this, _| this.design.board.tracks[0].width)
}

#[gpui::test]
fn the_usual_width_is_one_click_and_one_step(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    view.update(cx, |this, cx| this.select(Selection::Tracks(vec![0]), false, cx));
    cx.run_until_parked();
    let usual = view.update(cx, |this, cx| {
        let world = this.latest_world(cx).unwrap();
        ecad_route::Widths::of_track(world.rules(), &this.design.board.tracks[0]).usual
    });
    type_in(&view, cx, Figure::Width, "0.7");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(width(&view, cx), mm(0.7));
    // What is typed and not entered gives way to the click, and is no step of its own.
    type_in(&view, cx, Figure::Width, "0.9");
    view.read_with(cx, |this, cx| {
        assert_eq!(this.length_typed(Figure::Width, cx), Some(mm(0.9)))
    });
    press(cx, "usual Width");
    assert_eq!(width(&view, cx), usual);
    assert!(cx.debug_bounds("usual Width").is_none(), "it has the usual width now");
    // The next entry in the same box counts too.
    type_in(&view, cx, Figure::Width, "0.8");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(width(&view, cx), mm(0.8));
    for before in [usual, mm(0.7), mm(0.25)] {
        run(&view, cx, "undo");
        assert_eq!(width(&view, cx), before);
    }
}

#[gpui::test]
fn a_via_has_limits_for_its_ring_and_its_hole(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    view.update(cx, |this, cx| this.select(Selection::Vias(vec![0]), false, cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("limits Diameter").is_some() && cx.debug_bounds("limits Hole").is_some());
    assert!(cx.debug_bounds("current").is_some());
    // A figure that cannot be read leaves the bar where the board has it, and changes nothing.
    type_in(&view, cx, Figure::ViaHole, "0.3 apples");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    view.read_with(cx, |this, cx| {
        assert_eq!(this.length_typed(Figure::ViaHole, cx), Some(mm(0.3)));
        assert_eq!(
            this.editing.boxes.wrong(&Figure::ViaHole),
            Some("That is not a length.")
        );
        assert_eq!(this.design.board.vias[0].drill, mm(0.3));
    });
    // Round a hole that is wider than the usual via there is no usual diameter to take, only a usual hole.
    for (figure, words) in [(Figure::ViaSize, "0.9"), (Figure::ViaHole, "0.7")] {
        type_in(&view, cx, figure, words);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
    }
    assert!(cx.debug_bounds("usual Diameter").is_none() && cx.debug_bounds("usual Hole").is_some());
    // The whole net is one click away.
    press(cx, "Whole net");
    view.update_in(cx, |this, window, cx| this.run("wholenet", window, cx));
    view.read_with(cx, |this, _| {
        assert_eq!(this.selection, Selection::Net(this.design.board.vias[0].net))
    });
}
