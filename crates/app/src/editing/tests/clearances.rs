//! The clearance that is shaded while a track is laid, and what holds the track.

use std::sync::Arc;

use ecad_render::{Mark, Shade, Shading};

use super::{pairs_and_tuning::with_pair, refilling::with_area, several_nets, *};
use crate::settings::Settings;

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

fn shade(view: &Entity<Workspace>, cx: &VisualTestContext) -> Option<Shade> {
    view.read_with(cx, |this, _| this.clearance_shade())
}

fn room(view: &Entity<Workspace>, cx: &VisualTestContext) -> Arc<Shading> {
    shade(view, cx).expect("the clearance shows").room
}

/// The gap that is drawn round the track itself.
fn ring(view: &Entity<Workspace>, cx: &VisualTestContext) -> i64 {
    view.read_with(cx, |this, _| this.laying().unwrap().gap)
}

#[gpui::test]
fn the_clearance_shows_from_the_first_click_to_the_last(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    press(cx, "p t");
    assert!(shade(&view, cx).is_none(), "no track yet");
    click(&view, cx, 121., 110.);
    let first = room(&view, cx);
    cx.simulate_mouse_move(spot(&view, cx, 125., 108.), None, NONE);
    cx.run_until_parked();
    assert!(Arc::ptr_eq(&first, &room(&view, cx)), "a move asks for nothing new");
    let near = shade(&view, cx).unwrap().near.unwrap().0;
    assert!(near.distance(Point::mm(125., 108.)) < 50_000., "it follows the pointer");

    // The bottom has other things on it.
    press(cx, "-");
    assert!(!Arc::ptr_eq(&first, &room(&view, cx)));
    press(cx, "escape escape");
    assert!(shade(&view, cx).is_none());
}

#[gpui::test]
fn the_clearance_is_shown_near_the_pointer_everywhere_or_round_the_track(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    press(cx, "p t");
    click(&view, cx, 121., 110.);
    assert_eq!(ring(&view, cx), 0);
    run(&view, cx, "clearances");
    assert_eq!(said(&view, cx), "Clearance: everywhere.");
    assert!(shade(&view, cx).unwrap().near.is_none());
    run(&view, cx, "clearances");
    assert_eq!(said(&view, cx), "Clearance: off.");
    assert!(shade(&view, cx).is_none());
    assert!(ring(&view, cx) > 0, "the ring round the track takes its place");
    run(&view, cx, "clearances");
    assert!(shade(&view, cx).unwrap().near.is_some());
}

/// What the track lies against is outlined, with the gap, and nothing is where there is room.
#[gpui::test]
fn what_holds_the_track_is_outlined(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    press(cx, "p t");
    click(&view, cx, 121., 110.);
    let mut held = |x: f64, y: f64| {
        cx.simulate_mouse_move(spot(&view, cx, x, y), None, NONE);
        cx.run_until_parked();
        view.read_with(cx, |this, _| {
            let laying = this.laying().unwrap();
            let is_gap = |mark: &Mark| matches!(mark, Mark::Gap(..));
            let gaps = this.routing_marks().iter().filter(|mark| is_gap(mark)).count();
            assert_eq!(gaps, usize::from(laying.held_by.is_some()));
            assert_eq!(this.hold_words().len(), 2 * gaps, "the gap, and who asks for it");
            assert!(gaps == 0 || laying.in_the_way.is_empty(), "one or the other is said");
            laying.held_by.map(|(item, _)| item)
        })
    };
    assert_eq!(held(112., 110.), None);
    // Ever nearer to the via of the other net at 105, 110, straight and at a slant.
    let near = (0..20).map(|step| 1.4 - f64::from(step) * 0.05);
    let found: Vec<_> = near
        .flat_map(|d| [held(105. + d, 110.), held(105. + d, 110. + d)])
        .collect();
    let via = Some(ecad_render::Item::Via(1));
    assert!(
        found.contains(&via) && found.iter().all(|item| item.is_none() || *item == via),
        "{found:?}"
    );
    assert_eq!(held(112., 110.), None);
}

/// The words beside the gap would lie under the note at the pointer, so they join it where there is one.
#[gpui::test]
fn what_holds_the_track_is_said_in_one_note(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    press(cx, "p t");
    click(&view, cx, 121., 110.);
    let mut beside = |hide: bool| {
        view.update(cx, |this, _| {
            this.settings.routing.hide_heads_up = hide;
            this.set_grid_for_test(ecad_model::MM / 20);
        });
        let mut found = vec![];
        // Every place on the grid at the corner of the via of the other net at 105, 110.
        for (x, y) in (0..14).flat_map(|x| (0..14).map(move |y| (x, y))) {
            let at = spot(&view, cx, 105. + f64::from(x) * 0.05, 110. + f64::from(y) * 0.05);
            cx.simulate_mouse_move(at, None, NONE);
            cx.run_until_parked();
            view.read_with(cx, |this, _| {
                found.extend(this.hold_gap().map(|_| this.is_hold_beside_gap()));
            });
        }
        found
    };
    let alone = beside(false);
    assert!(alone.contains(&true), "{alone:?}");
    let with_figures = beside(true);
    assert!(
        !with_figures.is_empty() && !with_figures.contains(&true),
        "{with_figures:?}"
    );
}

#[gpui::test]
fn the_clearance_shows_for_a_pair(cx: &mut TestAppContext) {
    let file = with_pair();
    let (view, cx) = window(&file, cx);
    press(cx, "p i");
    assert!(shade(&view, cx).is_none());
    click(&view, cx, 109.175, 100.);
    assert!(shade(&view, cx).is_some(), "{}", said(&view, cx));
}

#[gpui::test]
fn the_clearance_shows_for_several_nets(cx: &mut TestAppContext) {
    let file = several_nets::with_rows();
    let (view, cx) = several_nets::ready(&file, cx);
    assert!(shade(&view, cx).is_none());
    several_nets::box_over_first(&view, cx);
    assert!(shade(&view, cx).is_some(), "{}", said(&view, cx));
}

#[test]
fn settings_from_before_show_the_clearance() {
    let settings = Settings::read(&serde_json::json!({ "routing": { "mode": "push" } }));
    assert_eq!(settings.routing.clearance, Default::default());
    assert_eq!(settings.routing.clearance.strength, 0.36);
}
