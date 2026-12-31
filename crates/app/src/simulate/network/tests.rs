use gpui::TestAppContext;

use crate::{
    example,
    simulate::{Figure, ResultKind},
    workspace::tests::open,
};

#[gpui::test]
fn figures_of_a_supply_give_its_target_and_bad_ones_are_refused(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |w, cx| {
        let vdd = w.design.board.net("VDD").unwrap();
        w.simulate(ResultKind::Network, cx);
        w.figure_typed(Figure::Step(vdd), "-1", cx);
        w.figure_typed(Figure::Ripple(vdd), "150", cx);
        w.figure_typed(Figure::SupplyVolts(vdd), "0", cx);
        assert_eq!(w.simulation.setup.ripples, vec![]);
        w.figure_typed(Figure::SupplyVolts(vdd), "3.3", cx);
        w.figure_typed(Figure::Ripple(vdd), "3 %", cx);
        w.figure_typed(Figure::Step(vdd), "0.5", cx);
        // 3.3 V · 3 % / 0.5 A.
        let target = w.supply_target(vdd).unwrap();
        assert!((target - 0.198).abs() < 1e-12, "{target}");
        // A blank box goes back to the usual ripple of 5 %.
        w.figure_typed(Figure::Ripple(vdd), "", cx);
        assert!((w.supply_target(vdd).unwrap() - 0.33).abs() < 1e-12);
        let said = &w.simulation.setup.ripples;
        assert_eq!((said.len(), said[0].share, said[0].step), (1, None, Some(0.5)));
    });
}
