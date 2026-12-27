//! The forms by themselves, and the windows with real clicks and keys.

use ecad_make::footprint::{Limits, Style, make};
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};

use super::{
    Making,
    package_form::{Field, PackageForm},
};
use crate::{
    example,
    workspace::{View, Workspace, tests::open},
};

fn form(style: Style) -> PackageForm {
    let mut form = PackageForm::default();
    form.style = style;
    form
}

#[test]
fn every_kind_starts_with_a_package_that_can_be_made() {
    for style in Style::ALL.into_iter().filter(|style| *style != Style::Drawn) {
        for by_land in [false, true] {
            for exposed in [false, true] {
                let mut form = form(style);
                (form.by_land, form.exposed) = (by_land, exposed);
                let made = make(&form.package().unwrap(), &Limits::default());
                let made = made.unwrap_or_else(|why| panic!("{style:?}, {by_land}, {exposed}: {why}"));
                assert!(made.read.footprint.pads.len() > 1);
            }
        }
    }
}

/// The words `ecad_make` gives a body for are those the 3D view knows.
#[test]
fn a_body_is_named_only_where_the_3d_view_can_draw_it() {
    for style in Style::ALL.into_iter().filter(|style| *style != Style::Drawn) {
        let made = make(&form(style).package().unwrap(), &Limits::default()).unwrap();
        let footprint = &made.read.footprint;
        let drawn = ecad_render::three::generic(footprint, &ecad_parts::plain_layers());
        let named = !footprint.models.is_empty();
        assert!(!named || drawn.is_some(), "{style:?}");
        if let Some(drawn) = drawn.filter(|_| named) {
            assert_eq!(drawn.fit.on_pads, drawn.fit.leads, "{}", made.name);
        }
    }
}

#[test]
fn what_was_typed_for_one_kind_is_there_when_it_is_chosen_again() {
    let mut form = form(Style::GullWing);
    form.set(Field::Left, "8".into());
    form.set(Field::Right, "8".into());
    form.choose(Style::NoLead);
    assert_eq!(form.package().unwrap().sides, [4; 4]);
    form.choose(Style::GullWing);
    assert_eq!(form.package().unwrap().sides, [8, 0, 8, 0]);
    // What isn't on show doesn't count.
    form.set(Field::ExposedX, "wide".into());
    assert!(form.package().unwrap().exposed.is_none());
    form.exposed = true;
    assert!(form.package().unwrap_err().contains("wide"));
}

#[test]
fn what_is_missing_is_said() {
    let without = |field: Field| {
        let mut form = form(Style::NoLead);
        form.by_land = matches!(field, Field::ApartX | Field::PadWidth);
        form.set(field, " ".into());
        let made = form.package().and_then(|package| make(&package, &Limits::default()));
        made.err().unwrap_or_default()
    };
    assert!(without(Field::Pitch).contains("pitch"));
    assert!(without(Field::BodyX).contains("body"));
    assert!(without(Field::LeadWidth).contains("width of the leads"));
    assert!(without(Field::PadWidth).contains("width of the pads"));
    assert!(without(Field::ApartX).contains("across"));
    let mut sot = form(Style::GullWing);
    sot.set(Field::Left, "three".into());
    assert!(sot.package().unwrap_err().contains("whole number"));
}

fn opened<'a>(what: &'static str, cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let (view, cx) = open(example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(900.)));
    view.update_in(cx, |this, window, cx| this.run(what, window, cx));
    settle(cx);
    (view, cx)
}

fn settle(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(std::time::Duration::from_millis(400));
    cx.run_until_parked();
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(selector).unwrap_or_else(|| panic!("no {selector}"));
    cx.simulate_click(at.center(), Modifiers::default());
    settle(cx);
}

#[gpui::test]
fn a_footprint_follows_what_is_typed_and_opens_in_the_editor(cx: &mut TestAppContext) {
    let (view, cx) = opened("packagefp", cx);
    let pads = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        view.read_with(cx, |this, _| match &this.making.made {
            Some(super::Made::Footprint(made, _)) => made.read.footprint.pads.len(),
            _ => 0,
        })
    };
    assert_eq!(pads(&view, cx), 8);
    click("Package(0, Left)", cx);
    cx.simulate_input("7");
    settle(cx);
    assert_eq!(pads(&view, cx), 11);

    // What can't be read leaves the drawing as it was, and nothing can be created.
    cx.simulate_input("x");
    settle(cx);
    assert_eq!(pads(&view, cx), 11);
    assert!(view.read_with(cx, |this, _| this.making.wrong.is_some()));
    click("make it", cx);
    assert!(view.read_with(cx, |this, _| this.footprint.open.is_none()));

    click("Package(0, Left)", cx);
    cx.simulate_input("7");
    settle(cx);
    click("make it", cx);
    view.read_with(cx, |this, _| {
        assert_eq!(this.view, View::Footprint);
        let editor = this.footprint.open.as_deref().unwrap();
        assert_eq!(editor.history.footprint().pads.len(), 11);
        // It would be lost without a word otherwise.
        assert!(editor.has_changes());
    });
    // What was typed is there the next time.
    view.update_in(cx, |this, window, cx| this.open_making(Making::Footprint, window, cx));
    settle(cx);
    assert_eq!(pads(&view, cx), 11);
}

#[gpui::test]
fn a_pasted_table_of_pins_becomes_a_symbol(cx: &mut TestAppContext) {
    let (view, cx) = opened("pinssym", cx);
    assert!(view.read_with(cx, |this, _| this.making.made.is_none() && this.making.wrong.is_none()));
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
        "Pin\tName\tType\n1\tIN\tInput\n2\tGND\tGround\n3\tOUT\tOutput\n4\tVCC\tPower".into(),
    ));
    click("making table", cx);
    cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-v" } else { "ctrl-v" });
    settle(cx);
    assert_eq!(view.read_with(cx, |this, _| this.making.wrong.clone()), None);
    click("Part(Name)", cx);
    cx.simulate_input("AMP1");
    settle(cx);
    click("make it", cx);
    view.read_with(cx, |this, _| {
        assert_eq!(this.view, View::Symbol);
        let editor = this.symbol.open.as_deref().unwrap();
        assert_eq!((editor.name().as_str(), editor.has_changes()), ("AMP1", true));
        assert_eq!(editor.history.symbol().units[0].pins.len(), 4);
    });
}
