//! Changing layer while a track or a pair is on its way, by every way there is: the route goes on from a via at the
//! head, and Backspace takes the via and the layer change back together.

use ecad_model::LayerId;
use gpui::{ScrollDelta, ScrollEvent, point};

use super::{pairs_and_tuning::with_pair, refilling::with_area, *};

const TOP: LayerId = LayerId(0);
const INNER: LayerId = LayerId(1);
const SECOND: LayerId = LayerId(2);
const BOTTOM: LayerId = LayerId(3);

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

/// The layer the route goes on with after the next click, and whether it is still on its way.
fn state(view: &Entity<Workspace>, cx: &VisualTestContext) -> (LayerId, bool) {
    view.read_with(cx, |this, _| {
        (
            this.design.facts.copper[this.board_shows.layer],
            this.routing.is_under_way(),
        )
    })
}

fn vias_shown(view: &Entity<Workspace>, cx: &VisualTestContext) -> usize {
    view.read_with(cx, |this, _| this.laying().map_or(0, |laying| laying.vias.len()))
}

fn let_the_list_close(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(std::time::Duration::from_millis(500));
    cx.run_until_parked();
}

/// Ctrl+Shift and one line of the wheel, downwards. `sideways` sends it as macOS does with Shift held.
fn wheel_down(view: &Entity<Workspace>, cx: &mut VisualTestContext, x: f64, y: f64, sideways: bool) {
    let at = spot(view, cx, x, y);
    cx.simulate_mouse_move(at, None, NONE);
    let modifiers = Modifiers {
        control: true,
        shift: true,
        ..NONE
    };
    let delta = ScrollDelta::Lines(if sideways { point(-1., 0.) } else { point(0., -1.) });
    cx.simulate_event(ScrollEvent {
        position: at,
        delta,
        modifiers,
        ..Default::default()
    });
    cx.run_until_parked();
}

#[gpui::test]
fn every_way_of_changing_layer_keeps_the_track_on_its_way(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    press(cx, "p t");
    click(&view, cx, 121., 110.);
    click(&view, cx, 125., 108.);
    // The list at the pointer, and a number picks from it.
    press(cx, "<");
    view.read_with(cx, |this, _| assert!(this.overlay.is_some()));
    press(cx, "3");
    let_the_list_close(cx);
    // The list closes as it goes.
    view.read_with(cx, |this, _| {
        assert!(this.overlay.as_ref().is_none_or(|o| o.closing.is_some()))
    });
    assert_eq!(state(&view, cx), (BOTTOM, true));
    // The top takes the via away again, and the bottom asks for it once more.
    press(cx, "pageup");
    assert_eq!(state(&view, cx), (TOP, true));
    press(cx, "pagedown");
    assert_eq!(state(&view, cx), (BOTTOM, true));
    click(&view, cx, 127., 104.);
    assert_eq!((state(&view, cx), vias_shown(&view, cx)), ((BOTTOM, true), 1));
    // Backspace takes the click back with its via and its layer, and the track is still on its way.
    press(cx, "backspace");
    assert_eq!((state(&view, cx), vias_shown(&view, cx)), ((TOP, true), 0));
    // The via tool's key puts a via in, as in KiCad, and keeps the track.
    press(cx, "p v");
    view.read_with(cx, |this, _| assert_eq!(this.tool, "route"));
    assert_eq!(state(&view, cx), (INNER, true));
    wheel_down(&view, cx, 127., 104., false);
    assert_eq!(state(&view, cx), (SECOND, true));
    wheel_down(&view, cx, 127., 104., true);
    assert_eq!(state(&view, cx), (BOTTOM, true));
    click(&view, cx, 127., 104.);
    assert_eq!((state(&view, cx), vias_shown(&view, cx)), ((BOTTOM, true), 1));
}

#[gpui::test]
fn a_pair_goes_on_through_two_vias_and_takes_them_back(cx: &mut TestAppContext) {
    let file = with_pair();
    let (view, cx) = window(&file, cx);
    all_has_caught_up(&view, cx);
    press(cx, "p i");
    click(&view, cx, 109.175, 100.);
    click(&view, cx, 110., 104.);
    press(cx, "pagedown");
    assert_eq!(state(&view, cx), (BOTTOM, true));
    click(&view, cx, 110., 104.);
    assert_eq!((state(&view, cx), vias_shown(&view, cx)), ((BOTTOM, true), 2));
    press(cx, "backspace");
    assert_eq!((state(&view, cx), vias_shown(&view, cx)), ((TOP, true), 0));
    press(cx, "<");
    press(cx, "1");
    assert_eq!(state(&view, cx), (INNER, true));
}
