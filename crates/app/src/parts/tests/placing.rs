//! Putting parts on the board and in the schematic, and taking that back.

use gpui::{Modifiers, TestAppContext};

use super::{Project, click, in_the_middle, is_shown, place_of};
use crate::workspace::View;

#[gpui::test]
fn a_part_follows_the_pointer_and_is_one_step(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    let count = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |this, _| this.design.board.footprints.len());
    cx.simulate_keystrokes("p c");
    cx.run_until_parked();
    cx.simulate_input("res");
    cx.run_until_parked();
    // Enter in the search field places the best match.
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(!is_shown("parts window", cx));
    view.read_with(cx, |this, _| {
        assert!(this.editing.carried.is_some());
        assert_eq!(this.settings.parts.recent, ["Small:R"]);
    });
    assert_eq!(count(cx), 1, "it is on the board before it was placed");
    let board = view.read_with(cx, |this, _| this.sliding.drawn.panes[1]);
    let at = gpui::point(gpui::px(board.x + board.w / 2.), gpui::px(board.y + board.h / 2.));
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        let parts = &this.design.board.footprints;
        assert_eq!(parts.len(), 2);
        // R1 is taken.
        assert_eq!((parts[1].reference(), parts[1].value()), ("R2", "R"));
        assert_eq!(&*parts[1].library, "Small:R_0402");
        assert_eq!(this.editing.history().to_undo(), Some("Place a part"));
    });
    cx.simulate_keystrokes("cmd-z");
    cx.run_until_parked();
    assert_eq!(count(cx), 1);
    view.read_with(cx, |this, _| assert!(this.editing.history().to_undo().is_none()));
    cx.simulate_keystrokes("cmd-shift-z");
    cx.run_until_parked();
    assert_eq!(count(cx), 2);
}

#[gpui::test]
fn escape_puts_a_part_back(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    cx.simulate_keystrokes("p c");
    cx.run_until_parked();
    // A second press on a line places it at once.
    let row = place_of("part AMP4", cx);
    cx.simulate_event(gpui::MouseDownEvent {
        position: row,
        button: gpui::MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    cx.simulate_event(gpui::MouseUpEvent {
        position: row,
        button: gpui::MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert!(this.editing.carried.is_none());
        assert_eq!(this.design.board.footprints.len(), 1);
        assert!(this.editing.history().to_undo().is_none());
    });
}

#[gpui::test]
fn from_the_panel_the_browser_stays_open(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    cx.simulate_keystrokes("p c");
    cx.run_until_parked();
    click("dock parts", cx);
    click("part AMP4", cx);
    click("place part", cx);
    assert!(is_shown("parts panel", cx));
    view.read_with(cx, |this, _| assert!(this.editing.carried.is_some()));
}

#[gpui::test]
fn in_the_schematic_a_part_has_the_footprint_that_was_chosen(cx: &mut TestAppContext) {
    let project = Project::new();
    project.write("t.kicad_sch", SHEET);
    let (view, cx) = project.window(cx);
    view.update(cx, |this, cx| this.set_view(View::Schematic, cx));
    cx.run_until_parked();
    let placed = |cx: &mut gpui::VisualTestContext| {
        view.read_with(cx, |this, _| {
            let symbols = this.design.schematic.sheets[0].symbols.iter();
            let field = |symbol: &ecad_model::Symbol, name: &str| {
                let found = symbol.properties.iter().find(|field| &*field.name == name);
                found.map_or(String::new(), |field| field.text.text.to_string())
            };
            let said = symbols.map(|symbol| (field(symbol, "Reference"), field(symbol, "Footprint")));
            said.collect::<Vec<_>>()
        })
    };
    cx.simulate_keystrokes("p p");
    cx.run_until_parked();
    cx.simulate_input("res");
    cx.run_until_parked();
    view.update(cx, |this, cx| this.choose_footprint("Small:R_0603".into(), cx));
    cx.run_until_parked();
    click("place part", cx);
    assert!(!is_shown("parts window", cx));
    assert_eq!(placed(cx), [], "it is on the sheet before it was placed");
    in_the_middle(&view, 0., cx);
    let first = ("R1".to_owned(), "Small:R_0603".to_owned());
    assert_eq!(placed(cx), std::slice::from_ref(&first));
    // The next one follows at once.
    in_the_middle(&view, 90., cx);
    assert_eq!(placed(cx), [first.clone(), ("R2".into(), "Small:R_0603".into())]);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert_eq!(this.settings.parts.recent, ["Small:R"]));
    cx.simulate_keystrokes("cmd-z");
    cx.run_until_parked();
    assert_eq!(placed(cx), [first]);
    cx.simulate_keystrokes("cmd-z");
    cx.run_until_parked();
    assert_eq!(placed(cx), []);
}

const SHEET: &str = r#"(kicad_sch (version 20260306) (generator "eeschema") (uuid "00000000-0000-4000-8000-000000000001")
    (paper "A4") (lib_symbols) (sheet_instances (path "/" (page "1"))))"#;
