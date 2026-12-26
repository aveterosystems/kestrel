//! Temperatures measured on the real board, as they are typed in the panel.

use ecad_sim::{Heat, Measured};
use gpui::TestAppContext;

use crate::{
    drawings::DrawingId,
    example,
    simulate::{Figure, ResultKind, tests::solve},
    workspace::{Workspace, tests::open},
};

fn heat(w: &Workspace) -> &Heat {
    w.simulation.heat.as_ref().unwrap().results.heat.as_ref().unwrap()
}

#[gpui::test]
fn a_reading_moves_the_other_temperatures(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |w, cx| {
        w.simulate(ResultKind::Heat, cx);
        let part = w.design.facts.part_of["L2"];
        w.figure_typed(Figure::Watts(part), "1", cx);
    });
    solve(&view, cx);
    let under = Measured::Board("L2".into());
    let (before, warmer) = view.update(cx, |w, cx| {
        assert!(w.can_be_measured().contains(&under));
        w.add_measured(under.clone(), cx);
        assert!(!w.can_be_measured().contains(&under));
        // A place without a temperature changes nothing.
        assert!(w.simulation.setup.readings.is_empty());
        for wrong in ["warm", "900", "-90"] {
            assert!(!w.reading_typed(0, wrong, cx));
        }
        let air = w.simulation.setup.air.ambient_c;
        let found = heat(w).parts.iter().find(|p| p.part == "L2").unwrap().board;
        let warmer = (air + 1.2 * (found - air)).round();
        assert!(w.reading_typed(0, &format!("{warmer} °C"), cx));
        assert_eq!(w.reading_text(0), warmer.to_string());
        (heat(w).hottest[0].clone(), warmer)
    });
    solve(&view, cx);
    let told = view.update(cx, |w, cx| {
        assert!(heat(w).readings[0].used);
        let told = heat(w).hottest[0].clone();
        assert!(told.celsius > before.celsius && told.within / told.celsius < before.within / before.celsius);
        // From now on the settings may change, and the reading still counts.
        w.set_measured_as_set(false, cx);
        assert!(!w.measured_as_set());
        let part = w.design.facts.part_of["L2"];
        w.figure_typed(Figure::Watts(part), "2", cx);
        told
    });
    solve(&view, cx);
    view.update(cx, |w, cx| {
        let found = &heat(w).readings[0];
        assert!(found.used && found.expected.as_ref().unwrap().celsius < warmer);
        assert!(heat(w).hottest[0].celsius > told.celsius);
        w.set_measured_as_set(true, cx);
        w.reading_typed(0, "26", cx);
    });
    solve(&view, cx);
    view.update(cx, |w, cx| {
        assert!(w.measured_as_set() && !heat(w).readings[0].used);
        // An empty box keeps the row, and its cross takes that too.
        assert!(w.reading_typed(0, "", cx));
        assert!(w.simulation.setup.readings.is_empty() && w.simulation.measured.len() == 1);
        w.remove_measured(0, cx);
        assert!(w.simulation.measured.is_empty());
    });
}

#[gpui::test]
fn the_next_click_says_which_place_was_measured(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |w, cx| {
        w.simulate(ResultKind::Heat, cx);
        let at = w.design.board.footprints[0].place.at;
        w.pointer.spot = Some((DrawingId::Board, at));
        let warm = w.warm_parts().len();
        w.results_click(None, cx);
        assert!(w.simulation.measured.is_empty());
        w.simulation.picking = true;
        w.results_click(w.board_thing_at(at, cx), cx);
        let layer = "F.Cu".to_owned();
        assert_eq!(w.simulation.measured, [Measured::Spot { layer, at }]);
        // It was not about the part that lies there.
        assert!(!w.simulation.picking && w.warm_parts().len() == warm);
    });
}
