//! What data sheets say of parts, as it is typed in the panel.

use gpui::TestAppContext;

use crate::{
    example,
    simulate::{BodyFigure, Figure, ResultKind, tests::solve},
    workspace::tests::open,
};

#[gpui::test]
fn a_data_sheet_figure_gives_the_chip_its_temperature(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    let part = view.update(cx, |w, cx| {
        w.simulate(ResultKind::Heat, cx);
        let part = w.design.facts.part_of["L2"];
        w.figure_typed(Figure::Watts(part), "1", cx);
        part
    });
    let to_board = Figure::Body(part, BodyFigure::ToBoard);
    let to_top = Figure::Body(part, BodyFigure::ToTop);
    let mut chip = || {
        solve(&view, cx);
        view.read_with(cx, |w, _| {
            assert_eq!(w.simulation.problems, vec![]);
            let heat = w.simulation.heat.as_ref().unwrap().results.heat.as_ref().unwrap();
            let found = heat.parts.iter().find(|p| p.part == "L2").unwrap();
            found.junction.map(|chip| (chip, found.hottest))
        })
    };
    assert_eq!(chip(), None);
    view.update(cx, |w, cx| {
        for wrong in ["0", "-5", "warm"] {
            w.figure_typed(to_board, wrong, cx);
            assert_eq!(w.body_figure(part, BodyFigure::ToBoard), None);
        }
        w.figure_typed(to_board, "20", cx);
        w.figure_typed(to_top, "15", cx);
    });
    let mut chip = || {
        solve(&view, cx);
        view.read_with(cx, |w, _| {
            let heat = w.simulation.heat.as_ref().unwrap().results.heat.as_ref().unwrap();
            let found = heat.parts.iter().find(|p| p.part == "L2").unwrap();
            found.junction.map(|chip| (chip, found.board))
        })
    };
    let (warm, board) = chip().unwrap();
    assert!((5. ..=20.).contains(&(warm - board)), "{warm} over {board}");
    view.update(cx, |w, cx| {
        // A new power keeps the figures, and the one to the top goes with the one to the board.
        w.figure_typed(Figure::Watts(part), "2", cx);
        assert_eq!(w.body_figure(part, BodyFigure::ToTop), Some(15.));
        w.figure_typed(to_board, "", cx);
        assert_eq!(w.body_figure(part, BodyFigure::ToTop), None);
        assert!(w.editing.history().depth() > 1, "each is a step");
    });
}
