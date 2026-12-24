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
    // A wire lights its net.
    click(&view, cx, (80., 58.42));
    view.read_with(cx, |this, _| {
        let net = this.selected_net().unwrap();
        assert_eq!(this.design.net_name(net), "MID");
        assert_eq!(this.lit_nets(), [net]);
    });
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
