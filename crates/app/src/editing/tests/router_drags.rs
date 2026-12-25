//! Dragging tracks and vias with the router, which keeps them joined and to the rules.

use ecad_model::TrackShape;

use super::{refilling::with_area, *};

/// Tracks as their two ends, in millimetres.
fn lines(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<[f64; 4]> {
    let of = |p: Point| [p.x as f64 / 1e6, p.y as f64 / 1e6];
    view.read_with(cx, |this, _| {
        let tracks = this.design.board.tracks.iter();
        let line = |track: &ecad_model::Track| match track.shape {
            TrackShape::Line { start, end } => Some([of(start), of(end)].concat().try_into().unwrap()),
            TrackShape::Arc(_) => None,
        };
        tracks.filter_map(line).collect()
    })
}

fn unlock_all(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update_in(cx, |this, window, cx| {
        this.select(Selection::Tracks(vec![2]), false, cx);
        this.run("lock", window, cx);
        this.select(Selection::Nothing, false, cx);
    });
    cx.run_until_parked();
}

#[gpui::test]
fn a_via_takes_its_track_along(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    unlock_all(&view, cx);
    drag(&view, cx, &[(121., 110.), (121., 111.), (123., 112.)], NONE);
    view.read_with(cx, |this, _| {
        assert!(this.is_held() && this.routing.is_under_way());
        // The board is still what it was, and what goes is hidden.
        assert_eq!(this.design.board.vias[0].at, Point::new(mm(121.), mm(110.)));
        assert!(this.routing.hidden().is_some());
    });
    let_go(cx);
    view.read_with(cx, |this, _| {
        assert!(!this.is_held() && this.drag.is_none() && this.routing.hidden().is_none());
        assert_eq!(this.command_title("undo"), "Undo drag via");
        let Selection::Vias(chosen) = &this.selection else {
            panic!("{:?}", this.selection)
        };
        assert_eq!(this.design.board.vias[chosen[0]].at, Point::new(mm(123.), mm(112.)));
        assert_eq!(this.connections.as_ref().unwrap().missing, 2);
    });
    all_has_caught_up(&view, cx);
    assert!(
        lines(&view, cx)
            .iter()
            .any(|l| l[2..] == [123., 112.] || l[..2] == [123., 112.])
    );
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    all_has_caught_up(&view, cx);
    assert_eq!(lines(&view, cx)[1], [121., 103., 121., 110.]);
}

#[gpui::test]
fn a_drag_with_the_router_can_be_given_up(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    unlock_all(&view, cx);
    let before = lines(&view, cx);
    let depth = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.editing.history().depth());
    let steps = depth(cx);
    drag(&view, cx, &[(121., 110.), (121., 111.), (123., 112.)], NONE);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    let_go(cx);
    assert_eq!((lines(&view, cx), depth(cx)), (before.clone(), steps));
    drag(&view, cx, &[(121., 110.), (121., 111.), (123., 112.)], NONE);
    let at = spot(&view, cx, 123., 112.);
    cx.simulate_mouse_down(at, MouseButton::Right, NONE);
    cx.simulate_mouse_up(at, MouseButton::Right, NONE);
    let_go(cx);
    assert_eq!((lines(&view, cx), depth(cx)), (before, steps));
    all_has_caught_up(&view, cx);
    view.read_with(cx, |this, _| {
        assert!(!this.routing.is_under_way() && this.drag.is_none())
    });
}

#[gpui::test]
fn the_command_drags_until_a_click(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    unlock_all(&view, cx);
    let at = spot(&view, cx, 121., 110.);
    cx.simulate_mouse_move(at, None, NONE);
    cx.simulate_keystrokes("m d");
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert!(this.drags_until_click() && !this.is_held()));
    let to = spot(&view, cx, 123., 113.);
    cx.simulate_mouse_move(to, None, NONE);
    click(&view, cx, 123., 113.);
    view.read_with(cx, |this, _| {
        assert_eq!(this.command_title("undo"), "Undo drag via");
        assert!(!this.drags_until_click());
        let at = Point::new(mm(123.), mm(113.));
        assert!(this.design.board.vias.iter().any(|via| via.at == at));
    });
}

#[gpui::test]
fn several_things_and_locked_ones_do_not_go_to_the_router(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    // The track is locked.
    drag(&view, cx, &[(121., 107.), (122., 107.), (124., 107.)], NONE);
    let_go(cx);
    assert_eq!(said(&view, cx), "This is locked.");
    view.read_with(cx, |this, _| assert!(!this.has_changes() && this.drag.is_none()));
    // With others it only moves, as it does with the command for that.
    view.update(cx, |this, cx| {
        this.select(Selection::of([Item::Via(1), Item::Footprint(0)]), false, cx)
    });
    drag(&view, cx, &[(105., 110.), (106., 110.), (108., 110.)], NONE);
    view.read_with(cx, |this, _| {
        assert!(this.editing.carried.is_some() && !this.routing.is_under_way())
    });
    let_go(cx);
    view.read_with(cx, |this, _| assert_eq!(this.command_title("undo"), "Undo move"));
}
