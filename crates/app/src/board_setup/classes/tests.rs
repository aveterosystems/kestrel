//! The page of net classes, used with clicks and keys.

use gpui::{Entity, TestAppContext, VisualTestContext};

use crate::{
    editing::Then,
    net_classes::tests::{BOARD, Project, VCC, press, run, said},
    workspace::{Workspace, tests::ALL},
};

fn type_in(cx: &mut VisualTestContext, words: &str) {
    cx.simulate_keystrokes(ALL);
    cx.simulate_input(words);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

/// What a class asks for, by its name.
fn class(view: &Entity<Workspace>, cx: &VisualTestContext, name: &str) -> Option<ecad_model::ClassSettings> {
    view.read_with(cx, |this, _| this.design.board.net_settings.class(name).cloned())
}

/// Names on show are looked up for good.
fn of(view: &Entity<Workspace>, cx: &VisualTestContext, what: &str, name: &str) -> &'static str {
    let id = class(view, cx, name).unwrap().id;
    format!("{what} {id}").leak()
}

#[gpui::test]
fn values_are_typed_refused_left_open_and_undone(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    run(&view, cx, "classes");
    press(cx, of(&view, cx, "Clearance", "Power"));
    type_in(cx, "0.4");
    let clearance = |cx: &VisualTestContext, name| class(&view, cx, name).unwrap().values.clearance;
    assert_eq!(clearance(cx, "Power"), Some(400_000));
    // The nets of the class are held to it at once.
    view.read_with(cx, |this, _| {
        let net = this.design.board.nets.iter().find(|net| &*net.name == "GND").unwrap();
        assert_eq!(this.design.board.classes[net.class as usize].clearance, Some(400_000));
    });
    type_in(cx, "-1");
    assert_eq!(clearance(cx, "Power"), Some(400_000));
    view.read_with(cx, |this, _| assert!(this.classes_page.boxes.first_wrong().is_some()));
    type_in(cx, "");
    assert_eq!(clearance(cx, "Power"), None, "as in the default class");
    run(&view, cx, "undo");
    assert_eq!(clearance(cx, "Power"), Some(400_000));
    // The default class is what the others fall back on.
    press(cx, of(&view, cx, "Clearance", "Default"));
    type_in(cx, "");
    assert_eq!(clearance(cx, "Default"), Some(200_000));
    view.read_with(cx, |this, _| {
        assert_eq!(
            this.classes_page.boxes.first_wrong(),
            Some("The default class needs a value here.")
        );
    });
}

#[gpui::test]
fn classes_are_added_named_coloured_and_removed(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    run(&view, cx, "classes");
    press(cx, "addclass");
    // Its name is ready to be typed over.
    cx.simulate_input("Clocks");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(class(&view, cx, "Clocks").is_some() && class(&view, cx, "Class 1").is_none());
    press(cx, "Clocks board colour");
    press(cx, "Violet");
    assert_eq!(class(&view, cx, "Clocks").unwrap().board_colour, Some(0x9a5be0));
    // The picker shuts, and the window it was opened from stays.
    cx.simulate_keystrokes("escape");
    press(cx, of(&view, cx, "Name", "Memory"));
    type_in(cx, "clocks");
    assert!(class(&view, cx, "Memory").is_some(), "the name is taken");
    type_in(cx, "RAM");
    view.read_with(cx, |this, _| {
        assert_eq!(this.design.class_name(ecad_model::NetId(3)), "RAM")
    });
    // A label on the schematic goes on naming a class that is gone.
    press(cx, "Remove Power");
    assert!(class(&view, cx, "Power").is_none());
    assert_eq!(
        said(&view, cx),
        "Labels on the schematic still say Power. Change them there."
    );
    assert!(cx.debug_bounds("Remove Default").is_none());
    view.read_with(cx, |this, _| assert_eq!(this.design.class_name(VCC), "Default"));

    view.update_in(cx, |this, window, cx| this.save(Then::Nothing, window, cx));
    cx.run_until_parked();
    let saved = project.saved();
    assert!(
        saved.contains(r#""name": "Clocks""#) && saved.contains(r#""netclass": "RAM""#),
        "{saved}"
    );
    assert!(
        saved.contains("rgb(154, 91, 224)") && !saved.contains(r#""name": "Power""#),
        "{saved}"
    );
}

#[gpui::test]
fn an_impedance_gives_the_widths_in_one_step(cx: &mut TestAppContext) {
    let stackup = r#"(setup (stackup (layer "F.Cu" (type "copper") (thickness 0.035))
        (layer "dielectric 1" (type "core") (thickness 1.51) (material "FR4") (epsilon_r 4.5) (loss_tangent 0.02))
        (layer "B.Cu" (type "copper") (thickness 0.035)))) (net 0 "")"#;
    let project = Project::of(&BOARD.replacen("(net 0 \"\")", stackup, 1));
    let (view, cx) = project.window(cx);
    run(&view, cx, "classes");
    let pair = |cx: &VisualTestContext| {
        let values = class(&view, cx, "Power").unwrap().values;
        (values.pair_width, values.pair_gap)
    };
    let before = pair(cx);
    press(cx, of(&view, cx, "PairTrack", "Power"));
    type_in(cx, "5 Ω");
    view.read_with(cx, |this, _| {
        assert_eq!(
            this.classes_page.boxes.first_wrong(),
            Some("Impedances go from 10 to 300 Ω.")
        );
    });
    assert_eq!(pair(cx), before);
    type_in(cx, "90 ohm");
    let after = pair(cx);
    assert!(
        after != before && after.0.is_some() && after.1 >= Some(200_000),
        "{after:?} {}",
        said(&view, cx)
    );
    let words = |cx: &VisualTestContext| {
        view.read_with(cx, |this, cx| {
            let id = this.design.board.net_settings.class("Power").unwrap().id;
            let state = this.classes_page.boxes.state(&(id, super::ClassBox::PairTrack));
            state.read(cx).value().to_string()
        })
    };
    assert!(
        words(cx).starts_with("0."),
        "the box still says {:?} with the keyboard in it",
        words(cx)
    );
    run(&view, cx, "undo");
    assert_eq!(pair(cx), before);
}
