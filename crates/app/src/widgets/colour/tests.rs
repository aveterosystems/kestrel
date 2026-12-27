use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};

use super::palette::{COLOURS, Shade};
use crate::{
    example,
    settings_window::SettingsPage,
    workspace::{Workspace, tests::open},
};

/// The picker of the first layer, open in Settings.
fn picker(cx: &mut TestAppContext) -> (gpui::Entity<Workspace>, &mut VisualTestContext) {
    let (view, cx) = open(example::design(), cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.simulate_resize(size(px(1480.), px(872.)));
    view.update_in(cx, |this, window, cx| {
        this.open_settings(Some(SettingsPage::Appearance), window, cx);
    });
    cx.run_until_parked();
    click("layer colour 0", cx);
    (view, cx)
}

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is shown"));
    cx.simulate_click(at.center(), Modifiers::default());
    cx.run_until_parked();
}

fn colour(view: &gpui::Entity<Workspace>, cx: &mut VisualTestContext) -> u32 {
    view.update(cx, |this, _| this.settings.looks.layer(0, 2))
}

fn type_code(words: &str, cx: &mut VisualTestContext) {
    click("hex", cx);
    cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-a" } else { "ctrl-a" });
    cx.simulate_input(words);
    cx.run_until_parked();
}

#[gpui::test]
fn dragging_out_of_the_shades_stops_at_their_corner_and_grey_keeps_the_hue(cx: &mut TestAppContext) {
    let (view, cx) = picker(cx);
    type_code("#3f86f2", cx);
    let shades = cx.debug_bounds("Strength and brightness").expect("shades");
    let drag = |to, cx: &mut VisualTestContext| {
        cx.simulate_mouse_down(shades.center(), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
    };
    drag(shades.origin - point(px(40.), px(40.)), cx);
    assert_eq!(colour(&view, cx), 0xffffff);
    drag(shades.top_right() + point(px(30.), px(-30.)), cx);
    let blue = colour(&view, cx);
    assert!(
        blue & 0xff == 0xff && blue >> 16 == 0,
        "{blue:06x} is a full blue again"
    );
    // Let go, it follows no more.
    cx.simulate_mouse_move(shades.center(), None, Modifiers::default());
    assert_eq!(colour(&view, cx), blue);
}

#[gpui::test]
fn a_code_is_taken_once_it_is_whole_and_anything_else_is_refused(cx: &mut TestAppContext) {
    let (view, cx) = picker(cx);
    let before = colour(&view, cx);
    type_code("#12ab", cx);
    assert_eq!(colour(&view, cx), before);
    cx.simulate_input("34");
    cx.run_until_parked();
    assert_eq!(colour(&view, cx), 0x12ab34);
    type_code("#f80", cx);
    assert_eq!(colour(&view, cx), 0x12ab34, "three digits wait for Enter");
    cx.simulate_keystrokes("enter");
    assert_eq!(colour(&view, cx), 0xff8800);
    type_code("blue", cx);
    cx.simulate_keystrokes("enter");
    assert_eq!(colour(&view, cx), 0xff8800);
    cx.run_until_parked();
    assert!(cx.debug_bounds("wrong hex").is_some());
    cx.simulate_input("r");
    cx.run_until_parked();
    assert!(cx.debug_bounds("wrong hex").is_none(), "it's gone with the next key");
}

#[gpui::test]
fn nothing_moves_when_the_first_colour_brings_the_reset(cx: &mut TestAppContext) {
    let (_, cx) = picker(cx);
    let shades = cx.debug_bounds("Strength and brightness");
    assert!(cx.debug_bounds("nocolour").is_none());
    click("Hue", cx);
    assert!(cx.debug_bounds("nocolour").is_some());
    assert_eq!(cx.debug_bounds("Strength and brightness"), shades);
}

#[gpui::test]
fn the_hue_is_pointed_at(cx: &mut TestAppContext) {
    let (view, cx) = picker(cx);
    type_code("#ff0000", cx);
    click("Hue", cx);
    assert_eq!(colour(&view, cx), 0x00ffff);
}

#[test]
fn the_palette_has_no_colour_twice() {
    let shades = |colour| Shade::ALL.map(|shade| shade.of(colour));
    let all: std::collections::BTreeSet<u32> = COLOURS.iter().flat_map(|(colour, _)| shades(*colour)).collect();
    assert_eq!(all.len(), COLOURS.len() * Shade::ALL.len());
}
