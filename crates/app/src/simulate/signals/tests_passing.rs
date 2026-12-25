//! Playing the field between the planes in the window. That the field is right is tested in the engine.

use gpui::TestAppContext;

use super::tests::settle;
use crate::{
    simulate::{
        Figure, ResultKind,
        signals::{Signal, tests_review::filled_example},
        tests::painted,
    },
    workspace::{Selection, View, Workspace, tests::open},
};

/// The player with its field worked out, for the first signal of which something is known.
fn play(cx: &mut TestAppContext) -> (gpui::Entity<Workspace>, &mut gpui::VisualTestContext, Signal) {
    let (view, cx) = open(filled_example(), cx);
    view.update(cx, |w, cx| {
        w.selection = Selection::Nothing;
        w.simulate(ResultKind::Signals, cx);
    });
    settle(cx);
    let signal = view.update(cx, |w, cx| {
        let review = &w.simulation.lines.review;
        let all = w.simulation.lines.all.clone().unwrap();
        let known = |s: &&Signal| review.of(**s).is_some_and(|c| c.iter().any(|c| c.lost.is_ok()));
        let signal = *all.iter().find(known).unwrap();
        w.figure_typed(Figure::Edge(signal.net), "50", cx);
        signal
    });
    settle(cx);
    view.update(cx, |w, cx| {
        w.show_signal(signal, cx);
        w.play_or_pause(cx);
        assert!(w.simulation.lines.passing.as_ref().unwrap().found.is_none());
    });
    settle(cx);
    (view, cx, signal)
}

/// How far it has come, if it plays.
fn playing(w: &Workspace) -> Option<f32> {
    let passing = w.simulation.lines.passing.as_ref().unwrap();
    passing.is_playing().then_some(passing.moment)
}

/// The furthest that any square is from no voltage, where 1 is the most there ever is.
fn furthest(w: &Workspace) -> f32 {
    let passing = w.simulation.lines.passing.as_ref().unwrap();
    let squares = super::passing::squares(passing.shown().unwrap(), passing.seconds().unwrap());
    let values = squares.iter().flat_map(|s| s.values);
    values.map(|v| (v - 0.5).abs() * 2.).fold(0., f32::max)
}

#[gpui::test]
fn the_edge_stands_still_or_plays_until_it_is_stopped_or_nobody_looks(cx: &mut TestAppContext) {
    // With reduced motion it stands still where there is most to see.
    cx.update(|cx| cx.set_reduce_motion(true));
    let (view, cx, signal) = play(cx);
    view.update(cx, |w, cx| {
        assert_eq!(playing(w), None);
        assert!((furthest(w) - 1.).abs() < 1e-3);
        assert_eq!(painted(w, cx), [true; 2]);
        // At the first moment nothing has come yet.
        w.go_to_moment(0., cx);
        assert!(furthest(w) < 0.06);
        w.play_or_pause(cx);
        assert_eq!(playing(w), Some(0.));
    });
    let wait = |cx: &mut gpui::VisualTestContext| {
        std::thread::sleep(std::time::Duration::from_millis(30));
        cx.executor().advance_clock(std::time::Duration::from_millis(40));
        cx.run_until_parked();
    };
    wait(cx);
    view.update(cx, |w, cx| {
        assert!(playing(w).unwrap() > 0.);
        w.play_or_pause(cx);
        assert_eq!(playing(w), None);
        w.play_or_pause(cx);
        assert!(playing(w).is_some());
        w.view = View::Board;
    });
    wait(cx);
    view.update(cx, |w, cx| {
        assert_eq!(playing(w), None);
        w.view = View::Simulate;
        // Another edge gives another picture, so this one goes.
        w.figure_typed(Figure::Edge(signal.net), "60", cx);
        assert!(w.simulation.lines.passing.is_none());
    });
}
