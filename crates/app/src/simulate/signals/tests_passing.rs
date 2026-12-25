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

fn start(cx: &mut TestAppContext, still: bool) -> (gpui::Entity<Workspace>, &mut gpui::VisualTestContext, Signal) {
    cx.update(|cx| cx.set_reduce_motion(still));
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
    (view, cx, signal)
}

#[gpui::test]
fn the_edge_stands_still_at_its_fullest_with_reduced_motion(cx: &mut TestAppContext) {
    let (view, cx, signal) = start(cx, true);
    settle(cx);
    view.update(cx, |w, cx| {
        let passing = w.simulation.lines.passing.as_ref().unwrap();
        assert!(!passing.is_playing() && passing.moment > 0.1);
        let space = passing.shown().unwrap();
        let fullest = super::passing::squares(space, passing.seconds().unwrap());
        let ends = fullest
            .iter()
            .flat_map(|s| s.values)
            .map(|v| (v - 0.5).abs())
            .fold(0., f32::max);
        assert!((ends - 0.5).abs() < 1e-3, "{ends}");
        let whole = fullest.last().unwrap().min[0] + fullest[0].side - fullest[0].min[0];
        assert!((whole / space.moving.side - 1. + 1. / space.moving.cells as f64).abs() < 1e-9);
        assert_eq!(painted(w, cx), [true; 2]);
        // By hand to the first moment, when nothing has come yet.
        w.go_to_moment(0., cx);
        let passing = w.simulation.lines.passing.as_ref().unwrap();
        let space = passing.shown().unwrap();
        let first = super::passing::squares(space, passing.seconds().unwrap());
        assert!(first.iter().flat_map(|s| s.values).all(|v| (v - 0.5).abs() < 0.03));
        // Another edge is another picture, so this one goes.
        w.figure_typed(Figure::Edge(signal.net), "60", cx);
        assert!(w.simulation.lines.passing.is_none());
    });
}

#[gpui::test]
fn it_plays_until_it_is_stopped_or_nobody_looks(cx: &mut TestAppContext) {
    let (view, cx, _) = start(cx, false);
    let passing = |w: &Workspace| w.simulation.lines.passing.as_ref().map(|p| (p.is_playing(), p.moment));
    let found = |w: &Workspace| w.simulation.lines.passing.as_ref().unwrap().found.is_some();
    for _ in 0..600 {
        cx.run_until_parked();
        if view.read_with(cx, |w, _| found(w)) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let (playing, from) = view.read_with(cx, |w, _| passing(w)).unwrap();
    assert!(playing);
    std::thread::sleep(std::time::Duration::from_millis(30));
    cx.executor().advance_clock(std::time::Duration::from_millis(40));
    cx.run_until_parked();
    let (playing, now) = view.read_with(cx, |w, _| passing(w)).unwrap();
    assert!(playing && now > from);
    view.update(cx, |w, cx| {
        w.play_or_pause(cx);
        assert!(!passing(w).unwrap().0);
        w.play_or_pause(cx);
        assert!(passing(w).unwrap().0);
        w.view = View::Board;
    });
    cx.executor().advance_clock(std::time::Duration::from_millis(40));
    cx.run_until_parked();
    view.update(cx, |w, cx| {
        assert!(!passing(w).unwrap().0);
        w.view = View::Simulate;
        w.close_passing(cx);
        assert!(passing(w).is_none());
    });
}
