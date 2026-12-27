//! Drawing wires and buses, and marking pins as open.

use ecad_render::{Mark, Tone};

use super::*;

/// The corners of the wires that are new, in order.
fn new_wires(before: &ecad_model::Sheet, after: &ecad_model::Sheet) -> Vec<((f64, f64), (f64, f64))> {
    let old: Vec<_> = before.wires.iter().map(|w| (w.start, w.end)).collect();
    let new = after
        .wires
        .iter()
        .map(|w| (w.start, w.end))
        .filter(|w| !old.contains(w));
    new.map(|(a, b)| (millimetres(a), millimetres(b))).collect()
}

fn place_r3(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    click(view, cx, (50.8, 50.8));
    hover(view, cx, (76.2, 64.77));
    take_a_resistor(view, cx);
    click(view, cx, (76.2, 64.77));
    press(cx, "escape");
}

#[gpui::test]
fn a_wire_goes_from_pin_to_wire(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    place_r3(&view, cx);
    press(cx, "p w");
    // The pointer only has to be near.
    click(&view, cx, (76.8, 61.4));
    view.read_with(cx, |this, _| {
        assert!(this.sheet_tools.is_busy());
        assert_eq!(this.drafting.history().depth(), 1, "nothing is drawn yet");
    });
    click(&view, cx, (75.8, 58.2));
    assert_eq!(said(&view, cx), "Connected to MID.");
    assert_eq!(joined(&view, cx, "MID"), ["C1.1", "R1.2", "R2.1", "R3.1"]);
    let after = sheet(&view, cx);
    let dots: Vec<_> = after.junctions.iter().map(|j| millimetres(j.at)).collect();
    assert_eq!(dots, [(50.8, 58.42), (76.2, 58.42)], "the dot comes by itself");
    // The tool stays, ready for the next.
    view.read_with(cx, |this, _| {
        assert!(this.tool == "wire" && !this.sheet_tools.is_busy())
    });
    run(&view, cx, "undo");
    assert_eq!(joined(&view, cx, "MID"), ["C1.1", "R1.2", "R2.1"]);
    assert_eq!(sheet(&view, cx).junctions.len(), 1);
    all_has_caught_up(&view, cx);
}

#[gpui::test]
fn space_turns_the_corner_and_backspace_takes_it_back(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let before = sheet(&view, cx);
    press(cx, "p w");
    click(&view, cx, (63.5, 63.5));
    assert!(said(&view, cx).starts_with("Click a pin or wire to finish."));
    hover(&view, cx, (76.2, 68.58));
    press(cx, "space");
    click(&view, cx, (76.2, 68.58));
    click(&view, cx, (88.9, 68.58));
    press(cx, "backspace");
    hover(&view, cx, (83.82, 66.04));
    press(cx, "escape");
    let after = sheet(&view, cx);
    let corner = (63.5, 68.58);
    assert_eq!(
        new_wires(&before, &after),
        [((63.5, 63.5), corner), (corner, (76.2, 68.58))],
        "what was clicked stays"
    );
    view.read_with(cx, |this, _| assert_eq!(this.tool, "wire"));
    press(cx, "escape");
    view.read_with(cx, |this, _| assert_eq!(this.tool, "select"));
    run(&view, cx, "undo");
    assert_eq!(sheet(&view, cx).wires, before.wires);
}

#[gpui::test]
fn enter_a_double_click_and_the_right_button_end_a_wire(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    press(cx, "p w");
    for (n, y) in [(0, 62.23), (1, 64.77), (2, 67.31)] {
        let before = sheet(&view, cx);
        click(&view, cx, (63.5, y));
        match n {
            0 => {
                hover(&view, cx, (88.9, y));
                press(cx, "enter");
            }
            1 => double_click(&view, cx, (88.9, y)),
            _ => {
                click(&view, cx, (88.9, y));
                right_click(&view, cx, (92., y));
            }
        }
        assert_eq!(
            new_wires(&before, &sheet(&view, cx)),
            [((63.5, y), (88.9, y))],
            "way {n}"
        );
        view.read_with(cx, |this, _| assert!(!this.sheet_tools.is_busy()));
    }
    assert_eq!(steps(&view, cx), 3);
}

#[gpui::test]
fn joining_two_nets_is_said(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    press(cx, "p w");
    click(&view, cx, (50.8, 69.85));
    click(&view, cx, (76.2, 69.85));
    click(&view, cx, (76.2, 58.42));
    assert_eq!(said(&view, cx), "Connects GND and MID.");
}

#[gpui::test]
fn a_bus_joins_no_wires(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let before = sheet(&view, cx);
    press(cx, "p b");
    click(&view, cx, (76.2, 53.34));
    // It goes across the wire without stopping there.
    click(&view, cx, (76.2, 58.42));
    click(&view, cx, (76.2, 66.04));
    press(cx, "enter");
    let after = sheet(&view, cx);
    let buses: Vec<_> = after
        .wires
        .iter()
        .filter(|w| w.kind == ecad_model::WireKind::Bus)
        .collect();
    assert!(!buses.is_empty() && after.junctions.len() == before.junctions.len());
    assert_eq!(joined(&view, cx, "MID"), ["C1.1", "R1.2", "R2.1"]);
}

#[gpui::test]
fn an_open_pin_gets_its_mark(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    place_r3(&view, cx);
    run(&view, cx, "nc");
    click(&view, cx, (88.9, 66.04));
    assert_eq!(said(&view, cx), "Click an unconnected pin to mark it as no-connect.");
    click(&view, cx, (76.2, 60.96));
    assert_eq!(sheet(&view, cx).no_connects.len(), 1);
    assert_eq!(said(&view, cx), "R3 pin 1 marked as no-connect.");
    click(&view, cx, (76.2, 60.96));
    assert_eq!(sheet(&view, cx).no_connects.len(), 1);
    run(&view, cx, "undo");
    assert_eq!(sheet(&view, cx).no_connects.len(), 0);
}

#[gpui::test]
fn a_pin_catches_the_pointer_from_further_off_with_the_whole_sheet_in_view(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    place_r3(&view, cx);
    let lands_at = |cx: &mut VisualTestContext, points_per_mm: f64| {
        view.update(cx, |this, cx| {
            this.move_view(DrawingId::Sheet, cx, |eye| {
                let [from, to] = [0., 1.].map(|x| eye.on_canvas(Point::new(mm(x), 0))[0]);
                eye.zoom_at([500., 300.], points_per_mm / (to - from));
            });
            this.click_lands(Point::new(mm(74.8), mm(60.96)), cx).at
        })
    };
    assert_eq!(lands_at(cx, 2.8), Point::new(mm(76.2), mm(60.96)));
    // Close up the points of the grid beside it can be meant.
    assert_eq!(lands_at(cx, 20.), Point::new(mm(74.93), mm(60.96)));
}

#[gpui::test]
fn shift_space_steps_through_how_wires_bend(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let before = sheet(&view, cx);
    press(cx, "p w");
    // At any angle, chosen before the wire is begun.
    press(cx, "shift-space");
    assert_eq!(said(&view, cx), "Any angle.");
    click(&view, cx, (63.5, 63.5));
    click(&view, cx, (68.58, 66.04));
    // At 45° from there on.
    press(cx, "shift-space");
    assert_eq!(said(&view, cx), "45°.");
    click(&view, cx, (76.2, 68.58));
    press(cx, "escape");
    assert_eq!(
        new_wires(&before, &sheet(&view, cx)),
        [
            ((63.5, 63.5), (68.58, 66.04)),
            ((68.58, 66.04), (73.66, 66.04)),
            ((73.66, 66.04), (76.2, 68.58))
        ]
    );
    view.read_with(cx, |this, _| {
        assert_eq!(this.settings.wire_corners, crate::outlines::AreaCorners::FortyFive)
    });
    press(cx, "shift-space");
    assert_eq!(said(&view, cx), "90°.");
}

/// The ends of the wires of the sheet on show that lie on a line across it.
fn wires_at(view: &Entity<Workspace>, cx: &VisualTestContext, y: f64) -> Vec<(f64, f64)> {
    let sheet = sheet(view, cx);
    let ends = sheet.wires.iter().map(|w| (millimetres(w.start), millimetres(w.end)));
    let there = ends.filter(|(a, b)| a.1 == y && b.1 == y);
    let mut there: Vec<_> = there.map(|(a, b)| (a.0.min(b.0), a.0.max(b.0))).collect();
    there.sort_by(|a, b| a.partial_cmp(b).unwrap());
    there
}

#[gpui::test]
fn a_click_breaks_a_wire_and_the_tool_stays(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    press(cx, "p w");
    click(&view, cx, (63.5, 68.58));
    double_click(&view, cx, (101.6, 68.58));
    press(cx, "escape");
    assert_eq!(wires_at(&view, cx, 68.58), [(63.5, 101.6)]);
    press(cx, "e w");
    hover(&view, cx, (76.4, 68.9));
    view.read_with(cx, |this, cx| {
        let end = |x: f64| Point::new(mm(x), mm(68.58));
        let (from, to, red) = (end(74.93), end(77.47), Tone::Error);
        let marks = [Mark::Line(from, to, red), Mark::Dot(from, red), Mark::Dot(to, red)];
        assert_eq!(this.tool_marks(cx), marks);
    });
    // The second click of a double-click is no second break.
    double_click(&view, cx, (76.4, 68.9));
    assert_eq!(wires_at(&view, cx, 68.58), [(63.5, 74.93), (77.47, 101.6)]);
    // The next length, on the other piece.
    press(cx, "space");
    assert_eq!(said(&view, cx), "5.08 mm.");
    click(&view, cx, (88.9, 68.58));
    assert_eq!(
        wires_at(&view, cx, 68.58),
        [(63.5, 74.93), (77.47, 86.36), (91.44, 101.6)]
    );
    press(cx, "space");
    press(cx, "space");
    assert_eq!(said(&view, cx), "Whole segment.");
    click(&view, cx, (80., 68.58));
    assert_eq!(wires_at(&view, cx, 68.58), [(63.5, 74.93), (91.44, 101.6)]);
    view.read_with(cx, |this, _| {
        assert!(this.tool == "breakwire" && this.settings.wire_gap.is_none())
    });
    // Beside every wire nothing happens.
    let before = steps(&view, cx);
    click(&view, cx, (83.82, 73.66));
    assert_eq!(
        (said(&view, cx).as_str(), steps(&view, cx)),
        ("Click a wire or bus.", before)
    );
    press(cx, "ctrl-z ctrl-z ctrl-z");
    assert_eq!(wires_at(&view, cx, 68.58), [(63.5, 101.6)]);
    press(cx, "escape");
    view.read_with(cx, |this, _| assert_eq!(this.tool, "select"));
}

#[gpui::test]
fn breaking_a_wire_parts_its_net(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    assert_eq!(joined(&view, cx, "MID"), ["C1.1", "R1.2", "R2.1"]);
    run(&view, cx, "breakwire");
    click(&view, cx, (70., 58.42));
    all_has_caught_up(&view, cx);
    assert_ne!(joined(&view, cx, "MID"), ["C1.1", "R1.2", "R2.1"]);
    run(&view, cx, "undo");
    assert_eq!(joined(&view, cx, "MID"), ["C1.1", "R1.2", "R2.1"]);
}
