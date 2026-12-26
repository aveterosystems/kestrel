//! Clicks, boxes and Tab.

use super::*;

#[gpui::test]
fn clicks_and_boxes_select_things(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 50.8));
    assert_eq!(selected(&view, cx), [Item::Symbol(0)]);
    click_with(&view, cx, (50.8, 66.04), SHIFT);
    click_with(&view, cx, (80., 58.42), SHIFT);
    assert_eq!(selected(&view, cx), [Item::Symbol(0), Item::Symbol(1), Item::Wire(2)]);
    click_with(&view, cx, (50.8, 50.8), SHIFT);
    assert_eq!(selected(&view, cx), [Item::Symbol(1), Item::Wire(2)]);
    // Whatever is whole in a box drawn to the right.
    drag(&view, cx, &[(43., 61.), (45., 65.), (60., 80.)], NONE);
    let_go(cx);
    assert_eq!(selected(&view, cx), [Item::Symbol(1), Item::Symbol(3)]);
    // The panel is about the net of a wire.
    click(&view, cx, (80., 58.42));
    view.read_with(cx, |this, _| {
        let net = this.selected_net().unwrap();
        assert_eq!(this.design.net_name(net), "MID");
        assert_eq!(this.lit_nets(), [net]);
    });
}

const ALT: Modifiers = Modifiers { alt: true, ..NONE };

/// Draws a wire of two pieces that ends on nothing, and gives their numbers.
fn draw_a_corner(view: &Entity<Workspace>, cx: &mut VisualTestContext, tool: &str) -> [Item; 2] {
    let before = sheet(view, cx).wires.len() as u32;
    press(cx, tool);
    click(view, cx, (63.5, 71.12));
    click(view, cx, (76.2, 71.12));
    click(view, cx, (76.2, 81.28));
    press(cx, "enter escape");
    assert_eq!(sheet(view, cx).wires.len() as u32, before + 2);
    [before, before + 1].map(Item::Wire)
}

fn is_lit(view: &Entity<Workspace>, cx: &VisualTestContext) -> bool {
    view.read_with(cx, |this, cx| this.sheet_canvas.read(cx).drawer().light.is_some())
}

#[gpui::test]
fn a_wire_is_taken_whole_and_then_by_the_piece(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let [across, down] = draw_a_corner(&view, cx, "p w");
    let (on_across, on_down) = ((69.85, 71.12), (76.2, 76.2));
    click(&view, cx, on_across);
    assert_eq!(selected(&view, cx), [across, down]);
    click(&view, cx, on_across);
    assert_eq!(selected(&view, cx), [across]);
    click(&view, cx, on_down);
    assert_eq!(selected(&view, cx), [down]);
    // Something else first, and it is the whole wire again. The right button keeps what is selected.
    click(&view, cx, (50.8, 50.8));
    click_with(&view, cx, on_down, SHIFT);
    assert_eq!(selected(&view, cx), [Item::Symbol(0), across, down]);
    click_with(&view, cx, on_down, SHIFT);
    assert_eq!(selected(&view, cx), [Item::Symbol(0)]);
    right_click(&view, cx, on_down);
    assert_eq!(selected(&view, cx), [across, down]);
    press(cx, "escape");
    // Dragging moves the piece under the pointer, and the other one stretches.
    click(&view, cx, on_across);
    drag(&view, cx, &[on_across, (69.85, 69.), (69.85, 66.04)], NONE);
    let_go(cx);
    let ends = |view: &Entity<Workspace>, cx: &VisualTestContext| {
        let wires = sheet(view, cx).wires.clone();
        let mut ends: Vec<_> = wires[3..]
            .iter()
            .flat_map(|w| [w.start, w.end])
            .map(millimetres)
            .collect();
        ends.sort_by(|a, b| a.partial_cmp(b).unwrap());
        ends.dedup();
        ends
    };
    assert_eq!(ends(&view, cx), [(63.5, 66.04), (76.2, 66.04), (76.2, 81.28)]);
    // Deleting takes all of it, in one step.
    press(cx, "escape");
    click(&view, cx, on_down);
    press(cx, "backspace");
    assert_eq!(sheet(&view, cx).wires.len(), 3);
    run(&view, cx, "undo");
    assert_eq!(sheet(&view, cx).wires.len(), 5);
}

#[gpui::test]
fn only_a_click_with_alt_lights_the_net(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let on = (80., 58.42);
    click(&view, cx, on);
    assert!(!is_lit(&view, cx));
    click_with(&view, cx, on, ALT);
    let net = view.read_with(cx, |this, _| this.selection.clone());
    assert!(is_lit(&view, cx) && matches!(net, Selection::Net(_)));
    click(&view, cx, on);
    assert!(!is_lit(&view, cx) && selected(&view, cx) == [Item::Wire(2)]);
}

#[gpui::test]
fn a_click_with_alt_lights_a_bus_too(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let bus = draw_a_corner(&view, cx, "p b");
    let on = (69.85, 71.12);
    press(cx, "p n");
    click(&view, cx, on);
    enter(cx, "D[0..1]");
    press(cx, "escape");
    click(&view, cx, (90., 80.));
    click(&view, cx, on);
    assert!(selected(&view, cx) == bus && !is_lit(&view, cx));
    click_with(&view, cx, on, ALT);
    assert!(is_lit(&view, cx));
    click(&view, cx, on);
    assert!(!is_lit(&view, cx));
}

#[gpui::test]
fn tab_goes_through_what_lies_beneath(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    // The junction with the ends of three wires.
    click(&view, cx, (50.8, 58.42));
    let first = selected(&view, cx);
    let mut seen = first.clone();
    for _ in 0..8 {
        press(cx, "tab");
        let now = selected(&view, cx);
        if now == first {
            break;
        }
        seen.extend(now);
    }
    seen.sort();
    assert_eq!(seen, [Item::Wire(0), Item::Wire(1), Item::Wire(2), Item::Junction(0)]);
}
