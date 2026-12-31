use gpui::TestAppContext;

use crate::{example, simulate::Figure, workspace::tests::open};

#[gpui::test]
fn figures_of_a_supply_give_its_target_and_bad_ones_are_refused(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |w, cx| {
        let vdd = w.design.board.net("VDD").unwrap();
        // The example feeds VDD and draws from it; a supply nobody has said anything of has no target.
        w.simulation.setup.sources.clear();
        w.simulation.setup.loads.clear();
        // Without a target nothing is judged: the heading says what is missing and no load is marked worst.
        assert_eq!(w.target_missing(vdd), Some("Type the supply voltage and step."));
        assert_eq!(w.worst_load(), None);
        // Nor does the board ring capacitors until the pointer is on the chart.
        assert_eq!(w.network_hertz(), None);
        w.simulation.network.hover = Some(1e6);
        assert_eq!(w.network_hertz(), Some(1e6));
        w.simulation.network.hover = None;
        w.figure_typed(Figure::Step(vdd), "-1", cx);
        w.figure_typed(Figure::Ripple(vdd), "150", cx);
        w.figure_typed(Figure::SupplyVolts(vdd), "0", cx);
        assert_eq!(w.simulation.setup.ripples, vec![]);
        w.figure_typed(Figure::SupplyVolts(vdd), "3.3", cx);
        assert_eq!(w.target_missing(vdd), Some("Type the step."));
        w.figure_typed(Figure::Ripple(vdd), "3 %", cx);
        w.figure_typed(Figure::Step(vdd), "0.5", cx);
        assert_eq!(w.target_missing(vdd), None);
        // 3.3 V · 3 % / 0.5 A.
        let target = w.supply_target(vdd).unwrap();
        assert!((target - 0.198).abs() < 1e-12, "{target}");
        // A blank box goes back to the usual ripple of 2 %.
        w.figure_typed(Figure::Ripple(vdd), "", cx);
        assert!((w.supply_target(vdd).unwrap() - 0.132).abs() < 1e-12);
        let said = &w.simulation.setup.ripples;
        assert_eq!((said.len(), said[0].share, said[0].step), (1, None, Some(0.5)));
    });
}
