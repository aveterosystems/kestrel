//! The keys that step through how tracks and vias are laid.

use ecad_model::ViaKind;
use ecad_route::{Corners, Mode, Through};

use super::{refilling::with_area, *};
use crate::keys::KeySet;

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

fn choices(view: &Entity<Workspace>, cx: &VisualTestContext) -> (Corners, Mode, Through) {
    let now = view.read_with(cx, |this, _| this.settings.routing);
    (now.corners, now.mode, now.through)
}

#[gpui::test]
fn each_choice_has_a_key_before_and_during_a_track(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    press(cx, "p t");
    let first = choices(&view, cx);
    assert_eq!(first, (Corners::FortyFive, Mode::WalkAround, Through::All));
    press(cx, "shift-space shift-r 6");
    assert_eq!(choices(&view, cx), (Corners::Rounded, Mode::Push, Through::Between));
    assert_eq!(said(&view, cx), "Vias: between the layers.");

    // The via that is to come changes at once.
    click(&view, cx, 121., 110.);
    cx.simulate_mouse_move(spot(&view, cx, 125., 108.), None, NONE);
    press(cx, "*");
    let kind = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.laying().unwrap().vias[0].kind);
    let mut kinds = vec![kind(cx)];
    for _ in 0..2 {
        press(cx, "6");
        kinds.push(kind(cx));
    }
    assert_eq!(kinds, [ViaKind::Blind, ViaKind::Micro, ViaKind::Through]);

    // All the way round.
    press(cx, "shift-space shift-space shift-space shift-r shift-r shift-r");
    assert_eq!(choices(&view, cx), first);
}

#[gpui::test]
fn the_kind_of_via_steps_with_kicad_keys_for_routes_and_for_one_placed_alone(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    view.update(cx, |this, _| {
        this.keys = crate::keys::Keys::new(KeySet::Kicad, Default::default())
    });
    press(cx, "x alt-shift-v");
    assert_eq!(choices(&view, cx).2, Through::Between);
    run(&view, cx, "via");
    // A via placed alone has the layers it joins to choose instead.
    press(cx, "alt-shift-v");
    assert_eq!(choices(&view, cx).2, Through::Between);
    assert_eq!(said(&view, cx), "Joins: F.Cu to In1.Cu.");
}
