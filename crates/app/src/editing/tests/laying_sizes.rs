//! The size and layers of what is laid next, chosen in the panel before and while it is laid.

use ecad_model::{LayerId, ViaKind, ViaSpan};

use super::{refilling::with_area, *};
use crate::{editing::boxes::Figure, fanout::span_name};

/// Types in a box of the panel instead of what is there, and Enter.
fn typed(view: &Entity<Workspace>, cx: &mut VisualTestContext, figure: Figure, words: &str) {
    view.update_in(cx, |this, window, cx| {
        let state = this.editing.boxes.state(&figure);
        state.update(cx, |s, cx| {
            s.focus(window, cx);
            s.set_value("", window, cx);
        });
    });
    cx.run_until_parked();
    cx.simulate_input(words);
    press(cx, "enter");
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

fn shown(view: &Entity<Workspace>, cx: &VisualTestContext, figure: Figure) -> Option<f64> {
    view.read_with(cx, |this, _| this.laying_figure(figure).map(|n| n / 1e6))
}

#[gpui::test]
fn a_via_placed_alone_has_the_size_and_layers_that_were_chosen(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    press(cx, "p v");
    let usual = (shown(&view, cx, Figure::NextVia), shown(&view, cx, Figure::NextHole));
    assert_eq!(usual, (Some(0.6), Some(0.3)));
    typed(&view, cx, Figure::NextVia, "0.9");
    typed(&view, cx, Figure::NextHole, "0.45");
    // A hole as wide as the via is refused, and changes nothing.
    typed(&view, cx, Figure::NextHole, "0.9");
    assert_eq!(shown(&view, cx, Figure::NextHole), Some(0.45));
    press(cx, "escape");
    press(cx, "p v");
    press(cx, "6");
    click(&view, cx, 121., 106.1);
    let last = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.design.board.vias.last().unwrap().clone());
    let via = last(cx);
    assert_eq!((via.size, via.drill), (mm(0.9), mm(0.45)));
    assert_eq!((via.kind, via.span), (ViaKind::Blind, (LayerId(0), LayerId(1))));
    // The panel stays with the tool, so the next one can be another.
    assert!(cx.debug_bounds("Size").is_some());
    view.update(cx, |this, cx| {
        this.set_laying_figure(Figure::NextVia, "", cx).unwrap().unwrap()
    });
    assert_eq!(
        (shown(&view, cx, Figure::NextVia), shown(&view, cx, Figure::NextHole)),
        usual
    );
}

#[gpui::test]
fn a_width_chosen_before_a_track_is_for_every_net_and_one_on_the_way_for_its_own(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    press(cx, "p t");
    let usual = shown(&view, cx, Figure::NextWidth);
    // The key that goes to the box, and what is typed takes the place of what is there.
    press(cx, "tab");
    cx.simulate_input("0.4");
    press(cx, "enter");
    assert_eq!(shown(&view, cx, Figure::NextWidth), Some(0.4));
    click(&view, cx, 121., 110.);
    assert_eq!(shown(&view, cx, Figure::NextWidth), Some(0.4));
    press(cx, "escape");
    typed(&view, cx, Figure::NextWidth, "");
    assert_eq!(shown(&view, cx, Figure::NextWidth), usual);
    click(&view, cx, 121., 110.);
    press(cx, "tab");
    cx.simulate_input("0.5");
    press(cx, "enter");
    assert_eq!(shown(&view, cx, Figure::NextWidth), Some(0.5));
    press(cx, "escape");
    // The next track of this net begins with it, and one of another net does not.
    click(&view, cx, 121., 110.);
    assert_eq!(shown(&view, cx, Figure::NextWidth), Some(0.5));
    press(cx, "escape");
    click(&view, cx, 109.175, 100.);
    view.read_with(cx, |this, _| assert!(this.routing.is_under_way()));
    assert_eq!(shown(&view, cx, Figure::NextWidth), usual);
}

#[gpui::test]
fn bends_keep_to_the_height_typed_until_it_is_emptied(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    run(&view, cx, "tune");
    assert_eq!(shown(&view, cx, Figure::BendHeight), None);
    typed(&view, cx, Figure::BendHeight, "0.8");
    typed(&view, cx, Figure::BendHeight, "0");
    view.read_with(cx, |this, _| assert_eq!(this.settings.routing.amplitude, Some(mm(0.8))));
    press(cx, "escape");
    run(&view, cx, "tune");
    typed(&view, cx, Figure::BendHeight, "");
    view.read_with(cx, |this, _| assert_eq!(this.settings.routing.amplitude, None));
}

#[gpui::test]
fn only_the_spans_of_the_stack_can_be_chosen(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    let names = |cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            let board = &this.design.board;
            let spans = this.spans_to_choose().into_iter();
            spans.map(|span| span_name(board, &span)).collect::<Vec<_>>()
        })
    };
    let free = ["Through", "F.Cu to In1.Cu", "F.Cu to In2.Cu", "F.Cu to In1.Cu, micro"];
    assert_eq!(names(cx), free);
    view.update(cx, |this, _| {
        let span = ViaSpan {
            layers: (LayerId(1), LayerId(2)),
            is_micro: false,
        };
        std::sync::Arc::make_mut(&mut this.design).board.spans = std::sync::Arc::new(vec![span]);
    });
    assert_eq!(names(cx), ["Through", "In1.Cu to In2.Cu"]);
}

#[gpui::test]
fn what_was_typed_counts_when_the_box_is_left(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    cx.update(|window, _| window.activate_window());
    press(cx, "p v tab");
    cx.simulate_input("0.9");
    view.update_in(cx, |this, window, cx| this.focus_figure(Figure::NextHole, window, cx));
    cx.run_until_parked();
    // The box is told that it was left with the next picture.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(shown(&view, cx, Figure::NextVia), Some(0.9));
    cx.simulate_input("0.5");
    press(cx, "enter");
    assert_eq!(shown(&view, cx, Figure::NextHole), Some(0.5));
}

#[gpui::test]
fn what_a_net_asks_for_itself_shows_while_it_is_routed_and_a_layer_it_is_kept_off_is_named(cx: &mut TestAppContext) {
    let file = with_area();
    let rules = r#"(version 1)
(rule own (condition "A.NetName == 'OUT'")
    (constraint track_width (opt 0.35mm)) (constraint via_diameter (opt 0.9mm)) (constraint hole_size (opt 0.4mm)))
(rule off (layer "B.Cu") (condition "A.NetName == 'OUT'") (constraint disallow track))
(rule off (layer inner) (condition "A.NetName == 'OUT'") (constraint disallow track))
"#;
    fs::write(file.0.join("small.kicad_dru"), rules).unwrap();
    let (view, cx) = window(&file, cx);
    press(cx, "p t");
    click(&view, cx, 121., 110.);
    let sizes = [Figure::NextWidth, Figure::NextVia, Figure::NextHole].map(|figure| shown(&view, cx, figure));
    assert_eq!(sizes, [Some(0.35), Some(0.9), Some(0.4)]);
    press(cx, "pagedown");
    assert_eq!(said(&view, cx), "The rules keep this net off B.Cu.");
    press(cx, "*");
    assert_eq!(said(&view, cx), "The rules keep this net on F.Cu.");
}
