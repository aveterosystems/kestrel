//! Drawing the last thing once more.

use super::*;

const REPEAT: &str = if cfg!(target_os = "macos") { "f1" } else { "insert" };

fn labels(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<(String, (f64, f64))> {
    let sheet = sheet(view, cx);
    let labels = sheet.labels.iter();
    labels.map(|l| (l.text.to_string(), millimetres(l.at))).collect()
}

/// How far down there are wires that begin at the left of a free place on the sheet.
fn wires(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<f64> {
    let sheet = sheet(view, cx);
    let starts = sheet.wires.iter().map(|w| millimetres(w.start.min(w.end)));
    starts.filter(|at| at.0 == 63.5).map(|at| at.1).collect()
}

#[gpui::test]
fn wires_and_their_labels_go_down_in_rows(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    run(&view, cx, "repeat");
    assert_eq!(said(&view, cx), "Nothing drawn yet to repeat.");
    press(cx, "p w");
    click(&view, cx, (63.5, 62.23));
    hover(&view, cx, (88.9, 62.23));
    press(cx, "enter");
    press(cx, REPEAT);
    press(cx, REPEAT);
    assert_eq!(said(&view, cx), "Wire placed.");
    assert_eq!(wires(&view, cx), [62.23, 64.77, 67.31]);
    view.read_with(cx, |this, _| assert_eq!(this.tool, "wire", "the tool stays"));
    press(cx, "p n");
    click(&view, cx, (76.2, 62.23));
    enter(cx, "D0");
    // The next label is on the pointer already, and this puts it on the next wire instead.
    press(cx, REPEAT);
    press(cx, REPEAT);
    let at = |name: &str, y| (name.to_owned(), (76.2, y));
    let rows = [at("D0", 62.23), at("D1", 64.77), at("D2", 67.31)];
    assert_eq!(labels(&view, cx).split_off(1), rows);
    // There is no fourth wire.
    let before = steps(&view, cx);
    press(cx, REPEAT);
    assert_eq!(
        (said(&view, cx).as_str(), steps(&view, cx)),
        ("No wire or pin for D3.", before)
    );
    // Each is one step.
    run(&view, cx, "undo");
    assert_eq!(labels(&view, cx).split_off(1), rows[..2]);
    all_has_caught_up(&view, cx);
}

#[gpui::test]
fn open_pins_get_their_marks_down_a_side(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    take_a_resistor(&view, cx);
    for y in [64.77, 67.31] {
        press(cx, "space");
        click(&view, cx, (88.9, y));
        press(cx, "space");
    }
    press(cx, "escape");
    let pins = |this: &Workspace| {
        let sheet = &this.design.schematic.sheets[0];
        let part = sheet.symbols.last().unwrap();
        let unit = ecad_nets::Page::new(&this.design.schematic, 0).unwrap().unit(part);
        ecad_nets::pins(sheet, part, unit)
            .map(|pin| millimetres(part.apply(pin.at)))
            .collect::<Vec<_>>()
    };
    let last = view.read_with(cx, |this, _| pins(this))[0];
    run(&view, cx, "nc");
    click(&view, cx, (last.0, last.1 - 2.54));
    press(cx, REPEAT);
    assert_eq!(sheet(&view, cx).no_connects.len(), 2);
    press(cx, REPEAT);
    assert_eq!(said(&view, cx), "Click an unconnected pin to mark it as no-connect.");
    assert_eq!(sheet(&view, cx).no_connects.len(), 2);
}

#[gpui::test]
fn a_bus_goes_down_a_step_as_well(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    press(cx, "p b");
    click(&view, cx, (63.5, 64.77));
    hover(&view, cx, (88.9, 64.77));
    press(cx, "enter");
    press(cx, REPEAT);
    assert_eq!(said(&view, cx), "Bus placed.");
    assert_eq!(wires(&view, cx), [64.77, 67.31]);
}

#[gpui::test]
fn a_repeated_part_follows_the_pointer(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    take_a_resistor(&view, cx);
    hover(&view, cx, (76.2, 64.77));
    press(cx, "space");
    click(&view, cx, (76.2, 64.77));
    press(cx, "escape");
    let placed = symbols(&view, cx).pop().unwrap();
    press(cx, REPEAT);
    click(&view, cx, (88.9, 64.77));
    let next = symbols(&view, cx).pop().unwrap();
    assert_eq!((placed.0.as_str(), next.0.as_str()), ("R3", "R4"));
    assert_eq!(
        (next.1, next.2),
        ((88.9, 64.77), placed.2),
        "turned as the last one was"
    );
}

#[gpui::test]
fn repeating_belongs_to_the_schematic(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    run(&view, cx, "vboard");
    let why = view.read_with(cx, |this, _| this.why_not("repeat"));
    assert_eq!(why.as_deref(), Some("Switch to the schematic first."));
}
