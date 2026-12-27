//! Breaking tracks, rounding their corners, dragging arcs and typing their radius.

use ecad_model::TrackShape;
use ecad_route::radius_of;

use super::{refilling::with_area, *};
use crate::{keys::stroke, overlays::OverlayContent};

/// The small board with all of its tracks free: a level one, an arc of 3 mm and an upright one.
fn free<'a>(cx: &'a mut TestAppContext) -> (Copy, Window<'a>) {
    let file = with_area();
    let text = file.text();
    let (tracks, rest) = text.split_once("(via").unwrap();
    let start = tracks.find("(segment").unwrap();
    let tracks = tracks[..start].to_owned() + &tracks[start..].replace("(locked yes)", "");
    fs::write(file.path(), tracks + "(via" + rest).unwrap();
    let shown = window(&file, cx);
    (file, shown)
}

/// The radii of the arcs, in millimetres.
fn radii(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<f64> {
    view.read_with(cx, |this, _| {
        let radii = this.design.board.tracks.iter().filter_map(radius_of);
        radii.map(|radius| (radius as f64 / 1e4).round() / 100.).collect()
    })
}

/// How many tracks there are, and what undo would take back.
fn standing(view: &Entity<Workspace>, cx: &VisualTestContext) -> (usize, String) {
    view.read_with(cx, |this, _| {
        (this.design.board.tracks.len(), this.command_title("undo").to_string())
    })
}

/// Whether nothing but an arc is selected.
fn an_arc_is_selected(view: &Entity<Workspace>, cx: &VisualTestContext) -> bool {
    view.read_with(cx, |this, _| match &this.selection {
        Selection::Tracks(chosen) => {
            matches!(chosen[..], [n] if radius_of(&this.design.board.tracks[n]).is_some())
        }
        _ => false,
    })
}

fn point_at(view: &Entity<Workspace>, cx: &mut VisualTestContext, x: f64, y: f64) {
    let at = spot(view, cx, x, y);
    cx.simulate_mouse_move(at, None, NONE);
    cx.run_until_parked();
}

fn type_radius(view: &Entity<Workspace>, cx: &mut VisualTestContext, typed: &str) {
    view.update_in(cx, |this, window, cx| this.focus_figure(Figure::Radius, window, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes(&stroke("Ctrl+A"));
    cx.simulate_input(typed);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    all_has_caught_up(view, cx);
}

#[gpui::test]
fn a_track_breaks_under_the_pointer_and_the_corner_follows(cx: &mut TestAppContext) {
    let (_file, (view, cx)) = free(cx);
    point_at(&view, cx, 121., 106.);
    cx.simulate_keystrokes("m b");
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert!(this.drags_until_click() && !this.is_held()));
    point_at(&view, cx, 123., 106.);
    click(&view, cx, 123., 106.);
    all_has_caught_up(&view, cx);
    view.read_with(cx, |this, _| {
        assert!(!this.drags_until_click());
        let corner = Point::new(mm(123.), mm(106.));
        let mut lines = this.design.board.tracks.iter().filter_map(|track| match track.shape {
            TrackShape::Line { start, end } => Some([start, end]),
            TrackShape::Arc(_) => None,
        });
        assert!(lines.any(|line| line.contains(&corner)));
        assert_eq!(this.connections.as_ref().unwrap().missing, 2);
    });
    assert_eq!(standing(&view, cx).1, "Undo break track");
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    assert_eq!(standing(&view, cx).0, 3);
}

#[gpui::test]
fn the_menu_breaks_a_track_where_it_was_asked_for(cx: &mut TestAppContext) {
    let (_file, (view, cx)) = free(cx);
    let line = |view: &Entity<Workspace>, cx: &mut VisualTestContext, x, y| {
        let at = spot(view, cx, x, y);
        cx.simulate_mouse_move(at, None, NONE);
        cx.simulate_mouse_down(at, MouseButton::Right, NONE);
        cx.simulate_mouse_up(at, MouseButton::Right, NONE);
        cx.run_until_parked();
        view.read_with(cx, |this, _| {
            assert!(matches!(this.overlay.as_ref().unwrap().what, OverlayContent::Menu(..)));
        });
        cx.debug_bounds("line Break this track")
    };
    // An arc can't be broken.
    assert!(line(&view, cx, 120.121, 100.879).is_none());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    let line = line(&view, cx, 114., 100.).unwrap().center();
    cx.simulate_mouse_move(line, None, NONE);
    cx.simulate_mouse_down(line, LEFT, NONE);
    cx.simulate_mouse_up(line, LEFT, NONE);
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert!(this.drags_until_click()));
    // Put down where it was broken, it is two tracks in a line.
    point_at(&view, cx, 114., 100.);
    click(&view, cx, 114., 100.);
    assert_eq!(standing(&view, cx), (4, "Undo break track".to_owned()));
}

#[gpui::test]
fn escape_gives_a_break_up(cx: &mut TestAppContext) {
    let (_file, (view, cx)) = free(cx);
    let before = standing(&view, cx);
    point_at(&view, cx, 121., 106.);
    cx.simulate_keystrokes("m b");
    point_at(&view, cx, 123., 106.);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(standing(&view, cx), before);
    // On an arc there is nothing to break.
    point_at(&view, cx, 120.121, 100.879);
    cx.simulate_keystrokes("m b");
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert!(!this.drags_until_click()));
    assert_eq!(
        said(&view, cx),
        "Point at or select a straight track that isn't in a group."
    );
}

#[gpui::test]
fn an_arc_has_its_radius_in_the_panel(cx: &mut TestAppContext) {
    let (_file, (view, cx)) = free(cx);
    click(&view, cx, 120.121, 100.879);
    assert_eq!(radii(&view, cx), [3.]);
    type_radius(&view, cx, "2");
    assert_eq!((radii(&view, cx), an_arc_is_selected(&view, cx)), (vec![2.], true));
    type_radius(&view, cx, "4.5");
    assert_eq!(radii(&view, cx), [4.5]);
    // The upright track ends 10 mm from the corner, and the level one after 7.
    type_radius(&view, cx, "40");
    let refused = |cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            this.editing.boxes.wrong(&Figure::Radius).map(str::to_owned)
        })
    };
    assert_eq!(refused(cx).as_deref(), Some("No room for this radius."));
    assert_eq!(radii(&view, cx), [4.5]);
    type_radius(&view, cx, "-1");
    assert_eq!(refused(cx).as_deref(), Some("Radius can't be negative."));
    // None at all is a sharp corner.
    type_radius(&view, cx, "0");
    assert_eq!((radii(&view, cx), standing(&view, cx).0), (vec![], 2));
}

#[gpui::test]
fn corners_between_selected_tracks_are_rounded_and_the_arcs_selected(cx: &mut TestAppContext) {
    let (_file, (view, cx)) = free(cx);
    click(&view, cx, 114., 100.);
    run(&view, cx, "roundcorners");
    assert_eq!(
        said(&view, cx),
        "Select the tracks on both sides of a corner, or a net."
    );
    click(&view, cx, 120.121, 100.879);
    type_radius(&view, cx, "0");
    let net = view.read_with(cx, |this, _| this.design.board.tracks[0].net);
    view.update(cx, |this, cx| this.select(Selection::Net(net), false, cx));
    run(&view, cx, "roundcorners");
    all_has_caught_up(&view, cx);
    assert_eq!(said(&view, cx), "Rounded 1 corner.");
    assert_eq!((radii(&view, cx), an_arc_is_selected(&view, cx)), (vec![1.5], true));
    assert_eq!(standing(&view, cx), (3, "Undo round corners".to_owned()));
    // There is no other to round.
    view.update(cx, |this, cx| this.select(Selection::Net(net), false, cx));
    run(&view, cx, "roundcorners");
    all_has_caught_up(&view, cx);
    assert_eq!(said(&view, cx), "No sharp corners between these tracks.");
}

#[gpui::test]
fn an_arc_that_is_dragged_stays_selected(cx: &mut TestAppContext) {
    let (_file, (view, cx)) = free(cx);
    drag(&view, cx, &[(120.121, 100.879), (119.8, 101.2), (119.4, 101.6)], NONE);
    view.read_with(cx, |this, _| assert!(this.is_held() && this.routing.is_under_way()));
    let_go(cx);
    all_has_caught_up(&view, cx);
    let [radius] = radii(&view, cx)[..] else { panic!() };
    assert!(radius > 5. && an_arc_is_selected(&view, cx), "{radius}");
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    assert_eq!(radii(&view, cx), [3.]);
}
