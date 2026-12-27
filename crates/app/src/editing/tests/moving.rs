//! Dragging things, turning them on the way, and giving it up.

use super::*;

#[gpui::test]
fn a_part_is_dragged_undone_redone_and_saved(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = file.text();
    view.update(cx, |this, _| this.settings.routing.leave_tracks = true);
    // It is taken by a pad, not by its middle, and still its own place ends up on the grid.
    drag(&view, cx, &[(110.8, 100.), (112., 101.), (113.9, 105.2)], NONE);
    view.read_with(cx, |this, _| {
        assert!(this.is_held() && this.selection == Selection::Parts(vec![0]));
        assert_eq!(this.design.board.footprints[0].place.at, Point::new(mm(110.), mm(100.)));
        assert!(!this.has_changes());
    });
    let_go(cx);
    assert_eq!(part(&view, cx, "R1"), (113., 105., 0.));
    all_has_caught_up(&view, cx);
    view.read_with(cx, |this, _| {
        assert!(this.has_changes() && this.editing.carried.is_none() && this.drag.is_none());
        assert_eq!(this.command_title("undo"), "Undo move");
        // Everything has caught up.
        assert!(this.editing.since.is_empty());
        assert_eq!(this.design.scene.board.footprints[0].place.at.x, mm(113.));
    });
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    all_has_caught_up(&view, cx);
    assert_eq!(part(&view, cx, "R1"), (110., 100., 0.));
    view.read_with(cx, |this, _| assert!(!this.has_changes()));
    cx.simulate_keystrokes("ctrl-y");
    cx.run_until_parked();
    assert_eq!(part(&view, cx, "R1"), (113., 105., 0.));
    all_has_caught_up(&view, cx);
    assert_eq!(file.text(), before);

    cx.simulate_keystrokes("ctrl-s");
    cx.run_until_parked();
    assert_eq!(said(&view, cx), "Saved small.kicad_pcb.");
    assert_eq!(place(&file.board(), "R1"), (113., 105., 0.));
    view.read_with(cx, |this, _| assert!(!this.has_changes()));
    // Nothing but the line with its place is other than it was.
    let after = file.text();
    let changed = before.lines().zip(after.lines()).filter(|(a, b)| a != b).count();
    assert_eq!((before.lines().count(), changed), (after.lines().count(), 1));
    assert!(after.contains("KiCad 11 may know this"));
}

#[gpui::test]
fn a_part_turns_and_goes_over_while_it_is_dragged(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    drag(&view, cx, &[(110., 100.), (112., 100.), (115., 104.)], NONE);
    cx.simulate_keystrokes("space");
    cx.simulate_keystrokes("l");
    cx.run_until_parked();
    let_go(cx);
    view.read_with(cx, |this, _| {
        let part = &this.design.board.footprints[0];
        assert_eq!(
            (part.side, part.place.at),
            (Side::Bottom, Point::new(mm(115.), mm(104.)))
        );
        assert_ne!(part.place.angle, 0.);
    });
    // All of it was one step.
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    all_has_caught_up(&view, cx);
    assert_eq!(part(&view, cx, "R1"), (110., 100., 0.));
    view.read_with(cx, |this, _| {
        assert_eq!(this.design.board.footprints[0].side, Side::Top)
    });
}

#[gpui::test]
fn alt_keeps_a_drag_level(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let alt = Modifiers { alt: true, ..NONE };
    drag(&view, cx, &[(110., 100.), (113., 101.), (118., 107.)], alt);
    let_go(cx);
    assert_eq!(part(&view, cx, "R1"), (118., 100., 0.));
}

#[gpui::test]
fn a_drag_can_be_given_up(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let nothing_happened = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        cx.run_until_parked();
        view.read_with(cx, |this, _| {
            assert!(this.editing.carried.is_none() && this.drag.is_none() && this.overlay.is_none());
            assert!(!this.has_changes() && this.why_not("undo").is_some());
        });
        assert_eq!(part(view, cx, "R1"), (110., 100., 0.));
    };
    drag(&view, cx, &[(110., 100.), (112., 100.), (115., 104.)], NONE);
    cx.simulate_keystrokes("escape");
    nothing_happened(&view, cx);
    all_has_caught_up(&view, cx);
    let_go(cx);
    nothing_happened(&view, cx);

    drag(&view, cx, &[(110., 100.), (112., 100.), (115., 104.)], NONE);
    let at = spot(&view, cx, 115., 104.);
    cx.simulate_mouse_down(at, MouseButton::Right, NONE);
    cx.simulate_mouse_up(at, MouseButton::Right, NONE);
    nothing_happened(&view, cx);
    let_go(cx);
    nothing_happened(&view, cx);

    // A hand that shakes a little only clicks.
    let at = spot(&view, cx, 110., 100.);
    cx.simulate_mouse_down(at, LEFT, NONE);
    cx.simulate_mouse_move(at + point(px(3.), px(0.)), LEFT, NONE);
    cx.simulate_mouse_up(at + point(px(3.), px(0.)), LEFT, NONE);
    nothing_happened(&view, cx);
}

#[gpui::test]
fn what_is_locked_stays_and_says_so(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    drag(&view, cx, &[(130., 100.), (132., 100.), (135., 104.)], NONE);
    let_go(cx);
    assert_eq!(part(&view, cx, "J1"), (130., 100., 90.));
    assert_eq!(said(&view, cx), "J1 is locked.");
    view.read_with(cx, |this, _| assert_eq!(this.selection, Selection::Parts(vec![1])));

    // With one that is free the other goes.
    view.update(cx, |this, cx| this.select(Selection::Parts(vec![0, 1]), false, cx));
    cx.simulate_keystrokes("ctrl-right");
    cx.run_until_parked();
    assert_eq!(part(&view, cx, "R1").0, 111.);
    assert_eq!(part(&view, cx, "J1").0, 130.);
    assert_eq!(said(&view, cx), "J1 is locked, so it stayed.");

    view.update(cx, |this, cx| this.select(Selection::Parts(vec![1]), false, cx));
    run(&view, cx, "lock");
    assert_eq!(said(&view, cx), "J1 is unlocked.");
    cx.simulate_keystrokes("shift-down");
    cx.run_until_parked();
    assert_eq!(part(&view, cx, "J1"), (130., 110., 90.));
}

#[gpui::test]
fn everything_or_the_copper_that_is_joined_is_selected(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let things = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.selection.things());
    cx.simulate_keystrokes("ctrl-a");
    // Three tracks, two vias, an area, two parts, and what is drawn on layers that are on show.
    let all = things(cx);
    assert!(all.len() >= 9 && all.contains(&Item::Zone(0)), "{all:?}");
    view.update(cx, |this, _| this.board_shows.filter = [true, true, true, false, true]);
    cx.simulate_keystrokes("ctrl-a");
    assert!(!things(cx).contains(&Item::Via(0)) && things(cx).contains(&Item::Track(0)));

    // From one track to all that it leads to, and from a net to what is on it.
    let joined = [Item::Track(0), Item::Track(1), Item::Track(2), Item::Via(0)];
    click(&view, cx, 115., 100.);
    cx.simulate_keystrokes("ctrl-h");
    assert_eq!(things(cx), joined);
    view.update(cx, |this, cx| {
        let net = this.design.board.net("OUT").unwrap();
        this.select(Selection::Net(net), false, cx);
    });
    cx.simulate_keystrokes("ctrl-h");
    assert_eq!(things(cx), joined);
    view.update(cx, |this, cx| this.select(Selection::Parts(vec![0]), false, cx));
    cx.simulate_keystrokes("ctrl-h");
    assert_eq!(said(&view, cx), "Select a net, track or via first.");
}
