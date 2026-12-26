//! The protocol and the impedance of a net, set in its properties.

use ecad_model::NetId;
use ecad_sim::Carrier;
use gpui::{Entity, TestAppContext, VisualTestContext, px, size};

use super::{Figure, ResultKind};
use crate::{
    example,
    net_classes::tests::select,
    workspace::{Selection, View, Workspace, tests::open},
};

/// The example's board with every section open.
fn window(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (view, cx) = open(example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(2600.)));
    view.update(cx, |w, cx| {
        w.fold_section("Signal", cx);
        w.set_view(View::Board, cx);
    });
    (view, cx)
}

fn net(view: &Entity<Workspace>, cx: &VisualTestContext, name: &str) -> NetId {
    view.read_with(cx, |w, _| w.design.board.net(name).unwrap())
}

/// Whether the properties draw a box for the impedance of this net.
fn has_box(view: &Entity<Workspace>, cx: &mut VisualTestContext, net: NetId) -> bool {
    view.update(cx, |w, cx| {
        w.simulation.fields.remove(&Figure::Target(net));
        cx.notify();
    });
    cx.run_until_parked();
    view.read_with(cx, |w, _| w.simulation.fields.contains_key(&Figure::Target(net)))
}

#[gpui::test]
fn only_a_single_net_that_carries_a_signal_has_them(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    let [usb, reset, gnd, supply] = ["USB.D+", "XTAL2.IN", "GND", "USB.VBUS"].map(|name| net(&view, cx, name));
    for (net, shown) in [(usb, true), (reset, true), (gnd, false), (supply, false)] {
        select(&view, cx, Selection::Net(net));
        assert_eq!(has_box(&view, cx, net), shown, "{net:?}");
    }
    // The Simulation panel has the same boxes beside the results.
    select(&view, cx, Selection::Net(usb));
    view.update(cx, |w, cx| w.simulate(ResultKind::Signals, cx));
    cx.run_until_parked();
    let drawn = view.update_in(cx, |w, window, cx| w.net_signal_section(usb, window, cx).is_some());
    assert!(!drawn);
}

#[gpui::test]
fn they_are_kept_without_a_review_of_the_whole_board(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    let usb = net(&view, cx, "USB.D+");
    select(&view, cx, Selection::Net(usb));
    view.update(cx, |w, cx| {
        let signal = ecad_sim::signals::Signal::of(&w.design.board, usb);
        assert!(w.speed_of(signal).unwrap().is_guess());
        let on = Carrier::Net(w.full_net_name(usb));
        w.set_protocol(on, Some("Ordinary logic".into()), cx);
        let speed = w.speed_of(signal).unwrap();
        assert_eq!((w.kind_name(speed), speed.is_guess()), ("Ordinary logic", false));
        assert!(w.simulation.lines.review.left == 0, "nobody sees it");
        w.figure_typed(Figure::Target(usb), "90", cx);
        assert_eq!(w.target_of(signal).unwrap().ohms, 90.);
        w.figure_typed(Figure::Target(usb), "0", cx);
        assert_eq!(w.target_of(signal).unwrap().ohms, 90., "no line has none");
        w.figure_typed(Figure::Target(usb), "", cx);
        assert!(w.target_of(signal).is_none());
    });
}

#[gpui::test]
fn what_is_typed_after_enter_goes_in_the_place_of_the_figure(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    let usb = net(&view, cx, "USB.D+");
    select(&view, cx, Selection::Net(usb));
    assert!(has_box(&view, cx, usb));
    view.update_in(cx, |w, window, cx| {
        w.simulation.fields[&Figure::Target(usb)]
            .input
            .update(cx, |input, cx| input.focus(window, cx));
    });
    for (typed, kept) in [("90", 90.), ("100", 100.), ("0", 100.)] {
        cx.simulate_input(typed);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let ohms = view.read_with(cx, |w, _| w.simulation.setup.signals.targets[0].ohms);
        assert_eq!(ohms, kept, "{typed}");
    }
}
