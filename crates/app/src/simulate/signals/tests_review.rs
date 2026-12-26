//! The review of the whole board in the window. What it finds is tested in the engine.

use std::sync::Arc;

use ecad_render::Item;
use ecad_rules::{ItemId, Rules};
use gpui::TestAppContext;

use super::tests::settle;
use crate::{
    design::Design,
    example,
    simulate::{
        Figure, ResultKind,
        signals::{Scope, Signal},
        tests::painted,
    },
    workspace::{Selection, tests::open},
};

/// The example with areas that keep clear of the vias of other nets.
pub(super) fn filled_example() -> Design {
    let design = example::design();
    let mut board = design.board.clone();
    let rules = Rules::new(&board, &Default::default(), crate::checks::strokes_of);
    let filled = ecad_fill::fill(rules, &Default::default()).unwrap();
    for (i, zone) in Arc::make_mut(&mut board.zones).iter_mut().enumerate() {
        Arc::make_mut(zone).fills = filled.fills(ItemId::Zone(i as u32));
    }
    Design::new(board, design.schematic.clone())
}

#[gpui::test]
fn the_whole_board_is_reviewed_and_again_what_was_made_faster(cx: &mut TestAppContext) {
    let (view, cx) = open(filled_example(), cx);
    view.update(cx, |w, cx| {
        w.selection = Selection::Nothing;
        w.simulate(ResultKind::Signals, cx);
        assert_eq!(w.simulation.lines.scope, Scope::Board);
        assert_eq!(w.selection, Selection::Nothing);
        assert!(w.simulation.lines.review.left > 0);
        // The fastest come first.
        let all = w.all_signals().to_vec();
        let rises: Vec<f64> = all.iter().filter_map(|s| Some(w.speed_of(*s)?.edge()?.rise)).collect();
        assert!(rises.is_sorted() && rises.len() > 3, "{rises:?}");
    });
    settle(cx);
    let (signal, before) = view.update(cx, |w, cx| {
        let review = &w.simulation.lines.review;
        assert!(review.is_done(), "{:?}", review.problems);
        let all = w.simulation.lines.all.clone().unwrap();
        let known = |s: &&Signal| review.of(**s).is_some_and(|c| c.iter().any(|c| c.lost.is_ok()));
        let signal = *all.iter().find(known).expect("one that changes layer between planes");
        let before = review.worst.len();
        assert!(!review.worst.iter().any(|w| w.0 == signal), "slow enough at first");
        w.figure_typed(Figure::Edge(signal.net), "50", cx);
        // The others are not worked out again.
        assert_eq!(w.simulation.lines.review.left, 1);
        (signal, before)
    });
    settle(cx);
    view.update(cx, |w, cx| {
        let worst = w.listed_changes().to_vec();
        assert!(worst.iter().any(|w| w.0 == signal), "{worst:?}");
        let most = |i: usize| worst[i].1.lost.unwrap().most;
        assert!((1..worst.len()).all(|i| most(i - 1) >= most(i)));
        // Going to one lights its signal, and the list stays.
        w.show_layer_change(signal, worst[0].1.at, cx);
        assert_eq!(w.simulation.lines.chosen, Some(signal));
        assert_eq!(w.simulation.lines.scope, Scope::Board);
        assert_eq!(w.selection, Selection::Net(signal.net));
        // Nor does a look at something else in between take it away.
        w.simulate(ResultKind::Heat, cx);
        w.simulate(ResultKind::Signals, cx);
        assert_eq!(w.simulation.lines.scope, Scope::Board);
        w.figure_typed(Figure::Edge(signal.net), "", cx);
    });
    settle(cx);
    view.update(cx, |w, cx| {
        assert_eq!(w.simulation.lines.review.worst.len(), before);
        // The colours are those of one signal, so the whole board has none.
        assert_eq!(painted(w, cx), [false; 2]);
        // A net picked on the board is looked at by itself.
        let track = w.design.board.tracks.iter().position(|t| t.net == signal.net).unwrap();
        w.signals_click(Some(Item::Track(track as u32)), cx);
        assert_eq!(w.simulation.lines.scope, Scope::Line);
    });
    settle(cx);
    view.update(cx, |w, cx| assert_eq!(painted(w, cx), [true; 2]));
}
