use gpui::{Modifiers, TestAppContext, VisualTestContext, px, size};

use super::{PAGES, SettingsPage};
use crate::{
    board_setup::SetupPage,
    design::Design,
    example,
    routing::{MODES, RoutingChoices},
    settings::Settings,
    workspace::tests::open,
};

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is shown"));
    cx.simulate_click(at.center(), Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn the_window_opens_on_what_was_asked_for_and_every_page_can_be_seen(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    view.update(cx, |this, _| this.assistant_is_signed_in());
    for (command, page) in [
        ("settings", SettingsPage::General),
        ("looks", SettingsPage::Appearance),
        ("keys", SettingsPage::Shortcuts),
        ("settings", SettingsPage::Shortcuts),
    ] {
        view.update_in(cx, |this, window, cx| this.run(command, window, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("settings").is_some(), "{command} opens it");
        view.update(cx, |this, _| assert_eq!(this.settings_page, page, "{command}"));
    }
    for (page, name) in PAGES {
        let selector: &'static str = Box::leak(format!("settings {name}").into_boxed_str());
        click(selector, cx);
        view.update(cx, |this, _| assert_eq!(this.settings_page, page));
    }
    cx.simulate_keystrokes("escape");
    view.update(cx, |this, _| {
        assert!(this.overlay.as_ref().is_none_or(|open| open.closing.is_some()));
    });
}

#[gpui::test]
fn a_setting_is_found_from_any_page_and_can_be_put_back(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    view.update_in(cx, |this, window, cx| {
        this.open_settings(Some(SettingsPage::General), window, cx);
        let input = this.inputs.settings.clone();
        input.update(cx, |input, cx| input.set_value("lettering", window, cx));
    });
    cx.run_until_parked();
    let usual = Settings::default().kicad_letters;
    click("KiCad's lettering", cx);
    view.update(cx, |this, _| assert_eq!(this.settings.kicad_letters, !usual));
    click("reset KiCad's lettering", cx);
    view.update(cx, |this, _| assert_eq!(this.settings.kicad_letters, usual));
    assert!(cx.debug_bounds("reset KiCad's lettering").is_none());
}

#[gpui::test]
fn the_assistant_is_switched_and_set_up_on_its_page(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    view.update_in(cx, |this, window, cx| {
        this.assistant_is_signed_in();
        this.open_settings(Some(SettingsPage::Assistant), window, cx);
    });
    cx.run_until_parked();
    let was = view.update(cx, |this, _| this.settings.assistant);
    click("Use the assistant", cx);
    view.update(cx, |this, _| assert_eq!(this.settings.assistant, !was));
}

#[gpui::test]
fn a_shortcut_is_kept_when_the_page_is_left_right_after_its_key(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    view.update_in(cx, |this, window, cx| {
        this.open_settings(Some(SettingsPage::Shortcuts), window, cx);
    });
    cx.run_until_parked();
    let own = |cx: &mut VisualTestContext| view.update(cx, |this, _| this.keys.own().get("about").cloned());
    // Left without a key, it stays as it was.
    click("keys about", cx);
    click("settings General", cx);
    assert_eq!(own(cx), None);
    click("settings Shortcuts", cx);
    click("keys about", cx);
    cx.simulate_keystrokes("ctrl-shift-f9");
    assert_eq!(own(cx), None, "a second key may follow");
    click("settings General", cx);
    assert!(own(cx).is_some());
}

#[gpui::test]
fn the_pages_of_the_board_are_listed_while_there_is_one(cx: &mut TestAppContext) {
    let (view, cx) = open(Design::nothing(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    for command in ["setup", "stack", "classes", "crosstalk"] {
        view.update_in(cx, |this, window, cx| {
            assert!(!this.is_available(command), "{command}");
            this.run(command, window, cx);
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("setup").is_none(), "{command} opens nothing");
    }
    view.update_in(cx, |this, window, cx| this.open_settings(None, window, cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("Net classes").is_none());
    view.update(cx, |this, cx| this.set_design(example::design(), None, cx));
    cx.run_until_parked();
    click("Net classes", cx);
    view.update(cx, |this, _| assert!(this.shows_setup()));
    click("settings Routing", cx);
    view.update(cx, |this, _| {
        assert!(!this.shows_setup() && this.settings_page == SettingsPage::Routing);
    });
}

#[gpui::test]
fn a_page_of_the_board_is_found_by_what_is_on_it(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    view.update_in(cx, |this, window, cx| {
        this.open_settings(None, window, cx);
        this.search_settings("annular", window, cx);
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("show Net classes").is_none());
    click("show Board limits", cx);
    view.update(cx, |this, cx| {
        assert!(this.shows_setup() && this.setup_page == SetupPage::Limits);
        assert_eq!(this.settings_asked(cx), "", "the page is seen, not the search");
    });
}

#[gpui::test]
fn a_drawn_choice_is_picked_and_put_back(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    view.update_in(cx, |this, window, cx| {
        this.open_settings(Some(SettingsPage::Routing), window, cx);
        this.search_settings("walk around", window, cx);
    });
    cx.run_until_parked();
    let usual = RoutingChoices::default().mode;
    let other = MODES.iter().position(|(mode, _)| *mode != usual).unwrap();
    click(format!("obstacles {other}").leak(), cx);
    view.update(cx, |this, _| assert_eq!(this.settings.routing.mode, MODES[other].0));
    click("reset At obstacles", cx);
    view.update(cx, |this, _| assert_eq!(this.settings.routing.mode, usual));
}

#[gpui::test]
fn a_setting_is_marked_in_the_drawing_while_it_is_pointed_at(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    view.update_in(cx, |this, window, cx| {
        this.open_settings(Some(SettingsPage::Routing), window, cx)
    });
    cx.run_until_parked();
    let at = cx.debug_bounds("clearanceShown").unwrap().center();
    cx.simulate_mouse_move(at, None, Modifiers::default());
    view.update(cx, |this, _| assert_eq!(this.inks().pointed_at, Some("clearanceShown")));
    let away = cx.debug_bounds("settings Board").unwrap().center();
    cx.simulate_mouse_move(away, None, Modifiers::default());
    view.update(cx, |this, _| assert_eq!(this.inks().pointed_at, None));
}
