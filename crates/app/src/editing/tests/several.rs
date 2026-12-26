//! Several parts of the board changed together, and what is said while a place is typed.

use super::*;

fn click_on(cx: &mut VisualTestContext, name: &'static str) {
    // Panels open by the clock on the wall.
    std::thread::sleep(std::time::Duration::from_millis(300));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("“{name}” is not shown"));
    cx.simulate_click(at.center(), NONE);
    cx.run_until_parked();
}

fn values(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<String> {
    view.read_with(cx, |this, _| {
        let footprints = this.design.board.footprints.iter();
        footprints.map(|f| f.value().to_owned()).collect()
    })
}

#[gpui::test]
fn one_click_gives_all_the_same_value_in_one_step(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    // The board has one resistor, so it gets another one of 47k.
    let (items, by) = (vec![Item::Footprint(0)], Point::mm(10., 0.));
    let another = ecad_edit::Command::Duplicate { items, by };
    let set = ecad_edit::Command::Set {
        items: vec![Item::Footprint(2)],
        to: ecad_edit::Setting::Value("47k".into()),
    };
    view.update(cx, |this, cx| {
        assert!(this.edit(&another, cx).is_some() && this.edit(&set, cx).is_some());
    });
    let before = values(&view, cx);
    assert_eq!(before, ["10k", "", "47k"]);

    // The connector has no value, which is left at that.
    view.update(cx, |this, cx| this.select(Selection::Parts(vec![0, 1, 2]), false, cx));
    cx.run_until_parked();
    click_on(cx, "box Value");
    click_on(cx, "value 1");
    assert!(cx.debug_bounds("value 1").is_none(), "they all say the same now");
    let after = values(&view, cx);
    assert!(after == ["47k", "", "47k"] || after == ["10k", "", "10k"], "{after:?}");
    run(&view, cx, "undo");
    assert_eq!(values(&view, cx), before);

    click_on(cx, "box Value");
    click_on(cx, "another value");
    cx.simulate_input("1k");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(values(&view, cx), ["1k", "", "1k"]);
    run(&view, cx, "undo");
    assert_eq!(values(&view, cx), before);
}

#[gpui::test]
fn a_place_being_typed_says_where_it_leads(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    view.update(cx, |this, cx| this.select(Selection::Parts(vec![0]), false, cx));
    cx.run_until_parked();
    let is_said = |cx: &mut VisualTestContext| cx.debug_bounds("moving to").is_some();
    assert!(!is_said(cx));
    view.update_in(cx, |this, window, cx| this.focus_figure(Figure::X, window, cx));
    cx.run_until_parked();
    assert!(!is_said(cx), "nothing has been typed yet");
    cx.simulate_input("100 + 5");
    cx.run_until_parked();
    assert!(is_said(cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(!is_said(cx), "it is there now");
    assert_eq!(part(&view, cx, "R1").0, 105.);
}
