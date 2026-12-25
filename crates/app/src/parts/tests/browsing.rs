//! Searching, shelves, stars, footprints and pins.

use ecad_parts::Weight;
use gpui::{Modifiers, TestAppContext, px, size};

use super::{Project, click, is_shown, on_show, place_of};
use crate::{layout::Panel, settings::Settings};

#[gpui::test]
fn typing_finds_a_part_and_shows_it_checked(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    cx.simulate_keystrokes("p c");
    cx.run_until_parked();
    assert!(is_shown("parts window", cx));
    assert!(is_shown("part R", cx) && is_shown("part AMP4", cx));
    cx.simulate_input("low amp");
    cx.run_until_parked();
    assert!(!is_shown("part R", cx) && is_shown("part AMP4", cx));
    assert_eq!(on_show(&view, cx).as_deref(), Some("AMP4"));
    view.read_with(cx, |this, _| {
        let part = this.parts.part.as_ref().unwrap();
        assert_eq!(part.footprint.as_deref(), Some("Small:SO4"));
        let said: Vec<_> = part.checks.iter().map(|check| (check.weight, &*check.text)).collect();
        let wanted = [
            (Weight::Bad, "Pin 5 has no pad on this footprint."),
            (Weight::Note, "There is no 3D model for this footprint."),
        ];
        assert_eq!(said, wanted);
    });
    // Nothing on this shelf matches, and from there one gets back to all.
    click("shelf Starred", cx);
    assert!(!is_shown("part AMP4", cx) && on_show(&view, cx).is_none());
    click("search all parts", cx);
    assert!(is_shown("part AMP4", cx));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!is_shown("parts window", cx));
}

#[gpui::test]
fn arrows_go_through_the_list_while_typing(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    cx.simulate_keystrokes("p c");
    cx.run_until_parked();
    let first = on_show(&view, cx);
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    let second = on_show(&view, cx);
    assert!(first.is_some() && second.is_some() && first != second);
    cx.simulate_keystrokes("down up");
    cx.run_until_parked();
    assert_eq!(on_show(&view, cx), first);
}

#[gpui::test]
fn stars_are_kept_and_shown_on_their_shelf(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    cx.simulate_keystrokes("p c");
    cx.run_until_parked();
    click("part AMP4", cx);
    click("star part", cx);
    click("shelf Starred", cx);
    assert!(is_shown("part AMP4", cx) && !is_shown("part R", cx));
    view.read_with(cx, |this, _| {
        let saved = serde_json::to_value(&this.settings).unwrap();
        assert_eq!(Settings::read(&saved).parts.starred, ["Small:AMP4"]);
    });
    click("star part", cx);
    assert!(!is_shown("part AMP4", cx));
}

#[gpui::test]
fn another_footprint_can_be_chosen(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    cx.simulate_keystrokes("p c");
    cx.run_until_parked();
    click("part R", cx);
    let footprint = |cx: &mut gpui::VisualTestContext| {
        view.read_with(cx, |this, _| this.parts.part.as_ref().unwrap().footprint.clone())
    };
    assert_eq!(footprint(cx).as_deref(), Some("Small:R_0402"));
    click("part footprint", cx);
    let [button, line] = ["part footprint", "choice R_0402"].map(|name| cx.debug_bounds(name).unwrap());
    assert!(
        (line.left() - button.left()).abs() < px(20.),
        "the list is at its button"
    );
    click("choice R_0603", cx);
    assert_eq!(footprint(cx).as_deref(), Some("Small:R_0603"));
    assert!(!is_shown("choice R_0402", cx));
    // It is still so when the part is chosen again.
    click("part AMP4", cx);
    click("part R", cx);
    assert_eq!(footprint(cx).as_deref(), Some("Small:R_0603"));
    // A press beside the list only shuts it.
    click("part footprint", cx);
    assert!(is_shown("choice R_0402", cx));
    click("part AMP4", cx);
    assert!(!is_shown("choice R_0402", cx));
    assert_eq!(on_show(&view, cx).as_deref(), Some("R"));
}

#[gpui::test]
fn pointing_at_a_pin_lights_all_that_are_joined(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    cx.simulate_keystrokes("p c");
    cx.run_until_parked();
    click("part AMP4", cx);
    assert!(!is_shown("part pins", cx));
    // The tests draw nothing on the graphics card, so the views have to be told their size.
    view.update(cx, |this, cx| {
        let part = this.parts.part.as_ref().unwrap();
        let ground = part.bench.joined.iter().position(|joined| joined.numbers.len() == 2);
        this.light_pins(ground, cx);
    });
    cx.run_until_parked();
    assert!(is_shown("part pins", cx));
    view.read_with(cx, |this, _| {
        let part = this.parts.part.as_ref().unwrap();
        assert_eq!(part.bench.joined[this.parts.lit.unwrap()].text(), "Pins 3, 4: GND");
    });
    // Away from the drawings nothing is lit.
    let away = place_of("part name", cx);
    let figure = place_of("figure Footprint", cx);
    cx.simulate_mouse_move(figure, None, Modifiers::default());
    cx.simulate_mouse_move(away, None, Modifiers::default());
    cx.run_until_parked();
    assert!(!is_shown("part pins", cx));
}

#[gpui::test]
fn the_browser_can_stay_beside_the_drawings(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    cx.simulate_keystrokes("p c");
    cx.run_until_parked();
    click("part AMP4", cx);
    click("dock parts", cx);
    assert!(is_shown("parts panel", cx) && !is_shown("parts window", cx));
    assert_eq!(on_show(&view, cx).as_deref(), Some("AMP4"));
    // It is remembered with the layout.
    view.read_with(cx, |this, _| {
        let saved = serde_json::to_value(&this.settings).unwrap();
        assert!(Settings::read(&saved).layout.is_on(Panel::Library));
    });
    // The keys that open the window go to the panel now, and the arrows work there.
    view.update_in(cx, |this, window, cx| this.focus.focus(window, cx));
    cx.simulate_keystrokes("p c");
    cx.simulate_input("res");
    cx.run_until_parked();
    assert!(!is_shown("parts window", cx));
    assert_eq!(on_show(&view, cx).as_deref(), Some("R"));
    click("part shelf", cx);
    click("choice My parts", cx);
    assert_eq!(on_show(&view, cx), None);
    click("dock parts", cx);
    assert!(is_shown("parts window", cx) && !is_shown("parts panel", cx));
}

#[gpui::test]
fn a_low_panel_still_has_its_button(cx: &mut TestAppContext) {
    let project = Project::new();
    let (_, cx) = project.window(cx);
    cx.simulate_keystrokes("p c");
    cx.run_until_parked();
    click("part AMP4", cx);
    click("dock parts", cx);
    assert!(is_shown("figure Symbol", cx));
    // The smallest that the window goes.
    cx.simulate_resize(size(px(900.), px(560.)));
    cx.run_until_parked();
    assert!(!is_shown("figure Symbol", cx));
    let [panel, button] = ["parts panel", "place part"].map(|name| cx.debug_bounds(name).unwrap());
    assert!(button.bottom() <= panel.bottom(), "{button:?} is outside {panel:?}");
}

#[gpui::test]
fn what_cannot_be_read_is_said_and_stops_nothing(cx: &mut TestAppContext) {
    let project = Project::new();
    project.write(
        "sym-lib-table",
        r#"(sym_lib_table (version 7) (lib (name "Gone")(type "KiCad")(uri "${KIPRJMOD}/gone.kicad_sym"))
            (lib (name "Torn")(type "KiCad")(uri "${KIPRJMOD}/torn.kicad_sym"))
            (lib (name "Small")(type "KiCad")(uri "${KIPRJMOD}/Small.kicad_sym")))"#,
    );
    project.write("torn.kicad_sym", "(kicad_symbol_lib (version 2025");
    let (view, cx) = project.window(cx);
    cx.simulate_keystrokes("p c");
    cx.run_until_parked();
    assert!(is_shown("part R", cx));
    click("library notes", cx);
    assert!(!is_shown("part R", cx));
    view.read_with(cx, |this, _| {
        let notes = &this.parts.search.as_ref().unwrap().index.notes;
        assert_eq!(notes.len(), 2, "{notes:?}");
    });
    click("library notes", cx);
    assert!(is_shown("part R", cx));
}
