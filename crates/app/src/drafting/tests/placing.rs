//! Placing parts, power symbols and bus entries.

use ecad_nets::property;

use super::*;

/// What a field of a part says.
fn says(view: &Entity<Workspace>, cx: &VisualTestContext, part: &str, field: &str) -> String {
    view.read_with(cx, |this, _| {
        let mut all = this.drafting.history().schematic().sheets[0].symbols.iter();
        let one = all.find(|s| &*s.instances[0].reference == part).unwrap();
        property(&one.properties, field).unwrap_or_default().to_owned()
    })
}

#[gpui::test]
fn another_part_has_the_value_of_the_one_it_is_like(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 50.8));
    fill(cx, "box Value", "47k");
    press(cx, "escape p p");
    view.read_with(cx, |this, _| {
        assert!(
            this.flags_on(DrawingId::Sheet).is_empty(),
            "no marks over what is drawn"
        )
    });
    click(&view, cx, (76.2, 64.77));
    press(cx, "escape");
    assert_eq!(says(&view, cx, "R3", "Value"), "47k");
    all_has_caught_up(&view, cx);
    view.read_with(cx, |this, _| {
        let parts: Vec<String> = this.parts_here().iter().map(|part| part.0.to_string()).collect();
        assert_eq!(parts, ["R1", "R2", "R3"], "though the board has no R3 yet");
    });
}

#[gpui::test]
fn a_part_follows_the_pointer_until_escape(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 50.8));
    hover(&view, cx, (76.2, 64.77));
    press(cx, "p p");
    view.read_with(cx, |this, _| assert_eq!(this.tool, "symbol"));
    assert_eq!(symbols(&view, cx).len(), 4, "it is not there before the click");
    click(&view, cx, (76.3, 64.9));
    assert_eq!(place_of(&view, cx, "R3"), (76.2, 64.77));
    assert_eq!(
        said(&view, cx),
        "Placed R3. P W wires it up, D U sends it to the board."
    );
    // The next one follows, turned as this one was.
    press(cx, "space");
    click(&view, cx, (88.9, 64.77));
    click(&view, cx, (88.9, 68.58));
    let all = symbols(&view, cx);
    let placed: Vec<_> = all[4..].iter().map(|s| (s.0.as_str(), s.2)).collect();
    assert_eq!(placed, [("R3", 0.), ("R4", 90.), ("R5", 90.)]);
    press(cx, "escape");
    view.read_with(cx, |this, _| {
        assert!(this.tool == "select" && this.drafting.carried.is_none());
    });
    assert_eq!(steps(&view, cx), 3);
    run(&view, cx, "undo");
    assert_eq!(symbols(&view, cx).len(), 6);
    all_has_caught_up(&view, cx);
}

#[gpui::test]
fn a_part_with_two_pins_opens_the_wire_it_is_put_on(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 50.8));
    hover(&view, cx, (80., 64.));
    press(cx, "p p");
    press(cx, "space");
    click(&view, cx, (88.9, 58.42));
    press(cx, "escape");
    let mid = joined(&view, cx, "MID");
    assert_eq!(mid.len(), 3, "{mid:?}");
    assert!(!mid.contains(&"C1.1".to_owned()));
    run(&view, cx, "undo");
    assert_eq!(joined(&view, cx, "MID"), ["C1.1", "R1.2", "R2.1"]);
}

#[gpui::test]
fn power_symbols_come_from_a_menu(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    hover(&view, cx, (76.2, 66.04));
    press(cx, "p o");
    // What the design uses stands first, the one it uses most on top, where the keyboard begins.
    press(cx, "enter");
    view.read_with(cx, |this, _| assert_eq!(this.tool, "power"));
    click(&view, cx, (76.2, 58.42));
    assert!(said(&view, cx).starts_with("Placed the ground") || said(&view, cx).starts_with("Placed GND"));
    press(cx, "escape");
    let ground = joined(&view, cx, "GND");
    assert_eq!(ground, ["C1.1", "C1.2", "R1.2", "R2.1", "R2.2"], "it is on the wire");
    run(&view, cx, "undo");
    assert_eq!(joined(&view, cx, "GND"), ["C1.2", "R2.2"]);
}

#[gpui::test]
fn copies_of_wires_do_not_melt_into_the_originals(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let before = sheet(&view, cx);
    // The wire from the divider to the sheet.
    click(&view, cx, (90., 58.42));
    assert!(matches!(selected(&view, cx)[..], [Item::Wire(_)]));
    run(&view, cx, "duplicate");
    click(&view, cx, (90., 63.5));
    let after = sheet(&view, cx);
    assert_eq!(after.wires.len(), before.wires.len() + 1);
    let new = after.wires.last().unwrap();
    assert_eq!((millimetres(new.start).1, millimetres(new.end).1), (63.5, 63.5));
    press(cx, "ctrl-z cmd-z");
    assert_eq!(sheet(&view, cx).wires, before.wires);
}

#[gpui::test]
fn a_bus_entry_can_be_turned_and_placed_again(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    hover(&view, cx, (76.2, 64.77));
    run(&view, cx, "entry");
    click(&view, cx, (76.2, 64.77));
    press(cx, "space");
    click(&view, cx, (83.82, 64.77));
    press(cx, "escape");
    let entries = sheet(&view, cx).bus_entries.clone();
    let way = |n: usize| millimetres(entries[n].1 - entries[n].0);
    assert_eq!((entries.len(), way(0), way(1)), (2, (2.54, -2.54), (-2.54, -2.54)));
}
