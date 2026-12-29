//! The rules beside the board, used with clicks and keys on a project of three nets with three classes.

use std::fs;

use ecad_model::Point;
use ecad_render::Item;
use gpui::{Entity, TestAppContext, VisualTestContext};

use super::RulesTab;
use crate::{
    net_classes::tests::{Project, press, run},
    workspace::{Selection, Workspace, tests::ALL},
};

const TWO: &str = "(version 1)
(rule low (condition \"A.NetName == 'VCC'\") (constraint clearance (min 0.3mm)))
# Mains
(rule high (condition \"A.NetName == 'VCC'\") (constraint clearance (min 0.4mm)))
";

fn project(rules: &str) -> Project {
    let project = Project::new();
    fs::write(project.path().with_extension("kicad_dru"), rules).unwrap();
    project
}

/// The window with the rules open.
fn window<'a>(project: &Project, cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let (view, cx) = project.window(cx);
    cx.update(|window, _| window.activate_window());
    run(&view, cx, "rules");
    (view, cx)
}

fn names(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<String> {
    view.update(cx, |this, _| {
        let rules = this.rules_now().unwrap();
        this.listed_rules(&rules)
            .iter()
            .map(|rule| rule.name.to_string())
            .collect()
    })
}

fn chosen(view: &Entity<Workspace>, cx: &VisualTestContext) -> Option<String> {
    view.read_with(cx, |this, _| {
        this.design_rules.chosen.as_ref().map(|chosen| chosen.name.to_string())
    })
}

fn lit(view: &Entity<Workspace>, cx: &VisualTestContext) -> usize {
    view.read_with(cx, |this, _| this.items_of_rules().map_or(0, |items| items.len()))
}

fn rule_file(view: &Entity<Workspace>, cx: &VisualTestContext) -> String {
    view.read_with(cx, |this, _| {
        let rules = &this.editing.history().board().custom_rules;
        rules.as_deref().unwrap_or_default().to_owned()
    })
}

fn wrong(view: &Entity<Workspace>, cx: &VisualTestContext) -> Option<String> {
    view.read_with(cx, |this, _| this.design_rules.boxes.first_wrong().map(str::to_owned))
}

fn enter(cx: &mut VisualTestContext, words: &str) {
    cx.simulate_keystrokes(&format!("{ALL} backspace"));
    cx.simulate_input(words);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

#[gpui::test]
fn a_rule_lights_what_it_covers_until_it_is_left(cx: &mut TestAppContext) {
    let project = project(TWO);
    let (view, cx) = window(&project, cx);
    assert_eq!(
        names(&view, cx),
        ["high", "low", "Memory", "Power", "Default", "Board limits"]
    );
    press(cx, "rule 3");
    assert_eq!(chosen(&view, cx).as_deref(), Some("Power"));
    assert_eq!(lit(&view, cx), 1, "the track of GND");
    // Something that is selected is lit in its place, and the rule comes back after it.
    view.update(cx, |this, cx| this.select(Selection::Tracks(vec![0]), false, cx));
    cx.run_until_parked();
    assert_eq!((lit(&view, cx), chosen(&view, cx).is_some()), (0, true));
    view.update(cx, |this, cx| this.select(Selection::Nothing, false, cx));
    assert_eq!(lit(&view, cx), 1);
    cx.simulate_keystrokes("escape");
    assert_eq!((lit(&view, cx), chosen(&view, cx)), (0, None));
    press(cx, "rule 5");
    assert_eq!(lit(&view, cx), 3, "the limits count for all copper");
    press(cx, "rule 5");
    assert_eq!(
        (lit(&view, cx), chosen(&view, cx)),
        (0, None),
        "a second click leaves it"
    );
    press(cx, "rule 2");
    press(cx, "Parts");
    assert_eq!(lit(&view, cx), 0, "nothing is lit for a list that is out of sight");
}

#[gpui::test]
fn the_arrows_change_which_rule_holds(cx: &mut TestAppContext) {
    let project = project(TWO);
    let (view, cx) = window(&project, cx);
    press(cx, "rule 1");
    press(cx, "Move up 1");
    assert_eq!(names(&view, cx)[..2], ["low", "high"]);
    assert_eq!(chosen(&view, cx).as_deref(), Some("low"), "the same rule stays chosen");
    let file = rule_file(&view, cx);
    let place = |words: &str| file.find(words).unwrap();
    assert!(
        place("# Mains") < place("rule high") && place("rule high") < place("rule low"),
        "{file}"
    );
    // The first one can't go any further up.
    press(cx, "Move up 0");
    assert_eq!(rule_file(&view, cx), file);
    run(&view, cx, "undo");
    assert_eq!(rule_file(&view, cx), TWO);
    assert_eq!(names(&view, cx)[..2], ["high", "low"]);
}

#[gpui::test]
fn a_clearance_is_typed_for_two_classes(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    press(cx, "Clearances");
    press(cx, "grid Classes(2, 1)");
    assert_eq!(lit(&view, cx), 2, "the tracks of both classes");
    enter(cx, "0.05");
    assert_eq!(
        wrong(&view, cx).as_deref(),
        Some("The board's least clearance is 0.1 mm.")
    );
    assert_eq!(rule_file(&view, cx), "");
    enter(cx, "0.35");
    assert_eq!(wrong(&view, cx), None);
    assert!(
        rule_file(&view, cx).contains("(min 0.35mm)"),
        "{}",
        rule_file(&view, cx)
    );
    press(cx, "class value");
    assert!(!rule_file(&view, cx).contains("(min"), "{}", rule_file(&view, cx));
    assert!(cx.debug_bounds("class value").is_none());
    run(&view, cx, "undo");
    assert!(rule_file(&view, cx).contains("(min 0.35mm)"));
}

#[gpui::test]
fn the_board_setup_has_the_same_grid(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    run(&view, cx, "setup");
    let page = |cx: &mut VisualTestContext, name: &'static str| {
        let all = cx.debug_bounds("setup").unwrap();
        let at = cx.debug_bounds(name).unwrap();
        assert!(all.contains(&at.center()), "{name} is in the window");
        press(cx, name);
    };
    view.update(cx, |this, cx| {
        this.setup_page = crate::board_setup::SetupPage::Clearances;
        cx.notify();
    });
    cx.run_until_parked();
    page(cx, "By object");
    page(cx, "setup Kinds(Via, Track)");
    enter(cx, "0.25");
    let file = rule_file(&view, cx);
    assert!(
        file.contains("Type == 'Via'") && file.contains("(min 0.25mm)"),
        "{file}"
    );
}

#[gpui::test]
fn two_objects_say_which_rule_holds(cx: &mut TestAppContext) {
    let project = project(TWO);
    let (view, cx) = window(&project, cx);
    press(cx, "What applies");
    let click = |cx: &mut VisualTestContext, thing: Option<u32>| {
        view.update(cx, |this, cx| {
            this.board_click(Point::ZERO, thing.map(Item::Track), false, false, cx)
        });
        cx.run_until_parked();
    };
    click(cx, Some(0));
    click(cx, Some(1));
    view.read_with(cx, |this, _| {
        assert_eq!(this.selection, Selection::Nothing);
        let (_, words, is_too_close) = this.pair_note().unwrap();
        assert_eq!(words, ["9.700 mm", "Rule 'high': 0.400 mm"]);
        assert!(!is_too_close && this.pair_mark().is_some());
    });
    // The third begins again, and a click on nothing takes both away.
    click(cx, Some(2));
    view.read_with(cx, |this, _| {
        assert_eq!(this.pair_for_rules().collect::<Vec<_>>(), [Item::Track(2)]);
        assert!(this.pair_note().is_none());
    });
    click(cx, None);
    view.read_with(cx, |this, _| assert_eq!(this.pair_for_rules().count(), 0));
    // On another tab a click selects, as it always does.
    view.update(cx, |this, cx| this.show_rules_tab(RulesTab::All, cx));
    click(cx, Some(1));
    view.read_with(cx, |this, _| assert_ne!(this.selection, Selection::Nothing));
}

#[gpui::test]
fn what_is_selected_is_the_first_pair(cx: &mut TestAppContext) {
    let project = project(TWO);
    let (view, cx) = window(&project, cx);
    view.update(cx, |this, cx| this.select(Selection::Tracks(vec![1, 2]), false, cx));
    press(cx, "What applies");
    view.read_with(cx, |this, _| {
        assert_eq!(
            this.pair_for_rules().collect::<Vec<_>>(),
            [Item::Track(1), Item::Track(2)]
        );
    });
    // Numbers mean other things once a track has gone.
    view.update(cx, |this, cx| this.select(Selection::Tracks(vec![0]), false, cx));
    run(&view, cx, "delete");
    view.read_with(cx, |this, _| assert_eq!(this.pair_for_rules().count(), 0));
}

#[gpui::test]
fn a_mistake_in_the_rule_file_is_told(cx: &mut TestAppContext) {
    let project = project("(version 1)\n(rule bad (constraint clearence (min 1mm)))\n");
    let (view, cx) = window(&project, cx);
    assert_eq!(names(&view, cx), ["Memory", "Power", "Default", "Board limits"]);
    view.update(cx, |this, _| {
        let rules = this.rules_now().unwrap();
        assert_eq!(rules.problems()[0].line, 2);
    });
    press(cx, "Clearances");
    press(cx, "grid Classes(0, 0)");
    enter(cx, "0.3");
    assert!(wrong(&view, cx).is_some(), "a file with a mistake isn't written to");
}

#[gpui::test]
fn an_error_leads_to_its_rule(cx: &mut TestAppContext) {
    let many: String = (0..40)
        .map(|n| format!("(rule r{n} (condition \"A.NetName == 'VCC'\") (constraint clearance (min 0.3mm)))\n"))
        .collect();
    let project = project(&format!("(version 1)\n{many}"));
    let (view, cx) = window(&project, cx);
    let show = |words: &str, cx: &mut VisualTestContext| {
        view.update(cx, |this, cx| this.show_rule(words, cx));
        cx.run_until_parked();
    };
    let is_in_sight = |cx: &mut VisualTestContext| {
        let row = cx.debug_bounds("rule 39").unwrap();
        view.update(cx, |this, _| this.scroll("rules").bounds().contains(&row.center()))
    };
    // The first rule of the file is the last to be asked.
    assert!(!is_in_sight(cx));
    show("Rule 'r0'", cx);
    assert_eq!(chosen(&view, cx).as_deref(), Some("r0"));
    assert!(is_in_sight(cx), "the list scrolls to it");
    show("Rule 'r0'", cx);
    assert!(
        chosen(&view, cx).is_some() && is_in_sight(cx),
        "asking twice doesn't leave it"
    );
    show("Rule 'gone'", cx);
    assert_eq!(chosen(&view, cx), None);
}
