//! Moving things: by dragging them, with the arrow keys, and turning them.

use super::*;

const COMMAND: Modifiers = if cfg!(target_os = "macos") {
    Modifiers { platform: true, ..NONE }
} else {
    Modifiers { control: true, ..NONE }
};

#[gpui::test]
fn a_dragged_part_keeps_its_wires(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    assert_eq!(joined(&view, cx, "MID"), ["C1.1", "R1.2", "R2.1"]);
    drag(&view, cx, &[(50.8, 66.04), (55., 66.04), (63.8, 68.4)], NONE);
    view.read_with(cx, |this, _| {
        // It goes with the pointer, but the schematic waits until it lands.
        assert_eq!(this.drafting.history().to_undo(), None);
        assert!(this.drafting.carried.is_some());
    });
    let_go(cx);
    assert_eq!(place_of(&view, cx, "R2"), (63.5, 68.58));
    assert_eq!(joined(&view, cx, "MID"), ["C1.1", "R1.2", "R2.1"]);
    // Ground touched the pin itself, and is still joined to it.
    assert_eq!(joined(&view, cx, "GND"), ["C1.2", "R2.2"]);
    all_has_caught_up(&view, cx);

    run(&view, cx, "undo");
    assert_eq!(place_of(&view, cx, "R2"), (50.8, 66.04));
    assert_eq!(selected(&view, cx).len(), 1, "what was moved stays selected");
}

#[gpui::test]
fn with_the_command_key_it_comes_off(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    drag(&view, cx, &[(50.8, 66.04), (55., 66.04), (71.12, 76.2)], COMMAND);
    let_go(cx);
    assert_eq!(place_of(&view, cx, "R2"), (71.12, 76.2));
    assert_eq!(joined(&view, cx, "MID"), ["C1.1", "R1.2"]);
}

#[gpui::test]
fn keys_turn_it_on_the_way_and_escape_puts_it_back(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let before = symbols(&view, cx);
    drag(&view, cx, &[(50.8, 50.8), (60., 50.8), (76.2, 50.8)], NONE);
    press(cx, "space x");
    press(cx, "escape");
    assert_eq!(symbols(&view, cx), before);
    // The button is still down, and drags nothing any more.
    let to = spot(&view, cx, (90., 80.));
    cx.simulate_mouse_move(to, LEFT, NONE);
    let_go(cx);
    assert_eq!(symbols(&view, cx), before);

    drag(&view, cx, &[(50.8, 50.8), (60., 50.8), (76.2, 50.8)], NONE);
    press(cx, "space");
    let_go(cx);
    let r1 = symbols(&view, cx).into_iter().find(|s| s.0 == "R1").unwrap();
    assert_eq!((r1.1, r1.2), ((76.2, 50.8), 90.));
    assert_eq!(joined(&view, cx, "MID"), ["C1.1", "R1.2", "R2.1"]);
    run(&view, cx, "undo");
    assert_eq!(symbols(&view, cx), before, "one step");
}

#[gpui::test]
fn turned_where_it_stands_it_leaves_the_wires(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let before = sheet(&view, cx).wires.clone();
    let swapped = (
        vec!["C1.1".into(), "R1.2".into(), "R2.2".into()],
        vec!["C1.2".into(), "R2.1".into()],
    );
    let nets = |cx: &VisualTestContext| (joined(&view, cx, "MID"), joined(&view, cx, "GND"));
    click(&view, cx, (50.8, 66.04));
    for turn in ["space space", "shift-space shift-space"] {
        press(cx, turn);
        assert_eq!(
            nets(cx),
            swapped,
            "{turn}: the pins changed places, and no net met another"
        );
        assert_eq!(sheet(&view, cx).wires, before);
        press(cx, "space space");
        assert_eq!(
            nets(cx),
            (
                vec!["C1.1".into(), "R1.2".into(), "R2.1".into()],
                vec!["C1.2".into(), "R2.2".into()]
            )
        );
    }
}

#[gpui::test]
fn quick_nudges_are_one_step(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let before = symbols(&view, cx);
    click(&view, cx, (50.8, 66.04));
    press(cx, "right right right down");
    assert_eq!(place_of(&view, cx, "R2"), (54.61, 67.31));
    press(cx, "space");
    assert_eq!(symbols(&view, cx)[1].2, 90.);
    run(&view, cx, "undo");
    assert_eq!(place_of(&view, cx, "R2"), (54.61, 67.31));
    run(&view, cx, "undo");
    assert_eq!(symbols(&view, cx), before);
}

#[gpui::test]
fn going_to_another_sheet_puts_back_what_is_carried(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let before = symbols(&view, cx);
    click(&view, cx, (50.8, 66.04));
    run(&view, cx, "move");
    hover(&view, cx, (90., 90.));
    view.update(cx, |this, cx| {
        assert!(this.drafting.carried.is_some());
        this.set_sheet(1, cx);
        assert!(this.drafting.carried.is_none());
        this.set_sheet(0, cx);
    });
    assert_eq!(symbols(&view, cx), before);
}
