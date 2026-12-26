//! An edge played along a track in the window. That its voltage is right is tested in the engine.

use std::{sync::Arc, time::Duration};

use gpui::{Entity, TestAppContext, VisualTestContext};

use super::{
    tests::{settle, signal},
    tests_review::filled_example,
    wiring::only_output,
};
use crate::{
    simulate::{Figure, ResultKind, signals::Scope, tests::painted},
    workspace::{Selection, View, Workspace, tests::open},
};

/// The window with a single line on show whose driver was chosen.
fn followed(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (view, cx) = open(filled_example(), cx);
    view.update(cx, |w, cx| {
        w.selection = Selection::Nothing;
        w.simulate(ResultKind::Signals, cx);
        let line = signal(w, "I2C.SDA");
        w.show_signal(line, cx);
    });
    settle(cx);
    view.update(cx, |w, cx| {
        assert!(w.route().is_some_and(|route| route.pins.len() > 1));
        w.set_driver(0, cx);
        // Quick and strong enough to ring.
        let net = w.simulation.lines.chosen.unwrap().net;
        w.figure_typed(Figure::Edge(net), "100", cx);
        w.figure_typed(Figure::DriverOhms(net), "10", cx);
    });
    settle(cx);
    (view, cx)
}

fn overshoot(w: &Workspace) -> f64 {
    w.simulation.lines.running.receiver().unwrap().1.overshoot
}

#[gpui::test]
fn what_is_at_the_ends_changes_the_edge_and_is_kept(cx: &mut TestAppContext) {
    let (view, cx) = followed(cx);
    let net = view.update(cx, |w, _| w.simulation.lines.chosen.unwrap().net);
    let before = view.update(cx, |w, _| overshoot(w));
    let type_in = |cx: &mut VisualTestContext, what: Figure, typed: &str| {
        view.update(cx, |w, cx| w.figure_typed(what, typed, cx));
        settle(cx);
        view.update(cx, |w, _| overshoot(w))
    };
    let slowed = type_in(cx, Figure::SeriesOhms(net), "120");
    assert!(before > 0.5 && slowed < before / 2., "{before} {slowed}");
    // What cannot be changes nothing, and an empty box takes the resistor out again.
    assert_eq!(type_in(cx, Figure::SeriesOhms(net), "-5"), slowed);
    assert_eq!(type_in(cx, Figure::SeriesOhms(net), ""), before);

    let (part, pad) = view.update(cx, |w, _| {
        let pin = w.route().unwrap().pins[1];
        (pin.part, pin.pad)
    });
    let settled = |w: &Workspace| w.simulation.lines.running.receiver().unwrap().1.settled;
    let open = view.update(cx, |w, _| settled(w));
    type_in(cx, Figure::EndOhms(net, part, pad), "50");
    let ended = view.update(cx, |w, _| settled(w));
    assert!(ended < open / 2., "{open} {ended}");
    type_in(cx, Figure::EndFarads(net, part, pad), "5 pF");
    view.update(cx, |w, _| {
        let saved = ecad_sim::Setup::from_json(&w.simulation.setup.to_json()).unwrap();
        let drive = saved.signals.drive("I2C.SDA");
        assert_eq!((drive.ends.len(), drive.ends[0].ohms), (1, Some(50.)));
        assert!((drive.ends[0].farads.unwrap() - 5e-12).abs() < 1e-24);
        assert_eq!(
            drive.from.unwrap().part,
            w.part_reference(w.route().unwrap().pins[0].part)
        );
    });
}

#[gpui::test]
fn the_edge_stands_still_or_plays_until_it_is_stopped_or_nobody_looks(cx: &mut TestAppContext) {
    // With reduced motion it stands still where the receiver is at its highest.
    cx.update(|cx| cx.set_reduce_motion(true));
    let (view, cx) = followed(cx);
    let playing = |w: &Workspace| w.simulation.lines.running.is_playing();
    view.update(cx, |w, cx| {
        assert!(w.edge_on_board().is_none());
        w.play_or_pause(cx);
        assert!(w.edge_on_board().is_some() && !playing(w));
        assert!(w.simulation.lines.running.share() > 0.);
        w.go_to_moment(0., cx);
        w.play_or_pause(cx);
        assert!(playing(w));
    });
    let wait = |cx: &mut VisualTestContext| {
        std::thread::sleep(Duration::from_millis(30));
        cx.executor().advance_clock(Duration::from_millis(40));
        cx.run_until_parked();
    };
    wait(cx);
    view.update(cx, |w, cx| {
        assert_eq!(painted(w, cx), [true; 2]);
        assert!(w.simulation.lines.running.share() > 0.);
        w.play_or_pause(cx);
        assert!(!playing(w));
        w.play_or_pause(cx);
        w.view = View::Board;
    });
    wait(cx);
    view.update(cx, |w, cx| {
        assert!(!playing(w));
        w.view = View::Simulate;
        assert!(w.edge_on_board().is_some());
        w.set_scope(Scope::Board, cx);
        assert!(w.edge_on_board().is_none());
        w.set_scope(Scope::Line, cx);
        w.close_edge(cx);
        assert!(w.edge_on_board().is_none());
    });
}

#[gpui::test]
fn only_a_pin_type_that_leaves_no_doubt_is_taken_for_the_driver(cx: &mut TestAppContext) {
    let (view, cx) = followed(cx);
    view.update(cx, |w, _| {
        let pins = w.route().unwrap().pins.clone();
        let mut board = w.design.board.clone();
        let mut typed = |types: [&str; 3]| {
            for (i, pin) in pins.iter().enumerate() {
                let kind = types.get(i).copied().unwrap_or("input");
                let part = Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[pin.part]);
                part.pads[pin.pad].pin_type = kind.into();
            }
            only_output(&board, &pins)
        };
        assert_eq!(typed(["input", "output", "tri_state"]), Some(1));
        assert_eq!(typed(["tri_state+no_connect", "input", "passive"]), Some(0));
        assert_eq!(typed(["output", "output", "input"]), None);
        assert_eq!(typed(["bidirectional", "bidirectional", "input"]), None);
    });
}
