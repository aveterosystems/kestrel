//! Cables given to connectors in the panel.

use gpui::TestAppContext;

use crate::{
    example,
    settings::Unit,
    simulate::{Figure, ResultKind, tests::solve},
    workspace::{Workspace, tests::open},
};

#[gpui::test]
fn a_connector_is_given_a_cable(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    let part = view.update(cx, |w, cx| {
        w.simulate(ResultKind::Heat, cx);
        let names = w.can_have_cable();
        let names = names.map(|l| l.iter().map(|p| w.part_reference(*p)).collect::<Vec<_>>());
        assert_eq!(names[0], ["J1", "J2", "J3", "J4", "J5", "J6"]);
        // The others are those with a power, such as the coil.
        assert!(names[1].contains(&"L2".into()) && !names[1].contains(&"R1".into()));
        let part = w.design.facts.part_of["J3"];
        w.simulation.cabled.push(part);
        assert!(!w.can_have_cable()[0].contains(&part));
        part
    });
    let without = {
        solve(&view, cx);
        view.read_with(cx, |w, _| hottest(w))
    };
    view.update(cx, |w, cx| {
        let size = Figure::CableSize(part, Unit::Mm);
        // Nothing else counts before there is a size, and a wrong one is not taken.
        w.figure_typed(Figure::CableAmps(part), "3", cx);
        for wrong in ["0", "-2", "thick"] {
            w.figure_typed(size, wrong, cx);
            assert_eq!(w.cable_at(part), None);
        }
        w.figure_typed(size, "2.5", cx);
        assert!(w.simulation.unsaved && w.knows_current_at(part));
        let first = w.design.board.footprints[part].pads[0].number.to_string();
        assert!(w.cable_figure_typed(Figure::CablePins(part), &format!("{first}, {first}"), cx));
        assert_eq!(w.cable_at(part).unwrap().pads, [first]);
        assert!(!w.cable_figure_typed(Figure::CablePins(part), "99", cx));
        assert!(!w.cable_figure_typed(Figure::CableAmps(part), "2 W", cx));
        assert!(w.cable_figure_typed(Figure::CablePins(part), "", cx));
        assert_eq!(w.cable_at(part).unwrap().pads, [""; 0]);
    });
    solve(&view, cx);
    view.update(cx, |w, cx| {
        assert_eq!(w.simulation.problems, vec![]);
        let heat = w.simulation.heat.as_ref().unwrap().results.heat.clone().unwrap();
        assert!(heat.cables[0].watts > 0. && heat.cables[0].amps > 0.);
        assert!(hottest(w) < without);
        // An empty size takes the cable off but leaves its row, and Remove takes that as well.
        w.figure_typed(Figure::CableSize(part, Unit::Mm), "", cx);
        assert!(w.cable_at(part).is_none() && w.simulation.cabled == [part]);
        w.figure_typed(Figure::CableSize(part, Unit::Mil), "14", cx);
        assert!((w.cable_at(part).unwrap().mm2 - 2.08).abs() < 0.01);
        w.remove_cable(part, false, cx);
        assert!(w.simulation.setup.cables.is_empty() && w.simulation.cabled.is_empty());
    });
}

fn hottest(w: &Workspace) -> f64 {
    let heat = w.simulation.heat.as_ref().unwrap().results.heat.as_ref().unwrap();
    heat.hottest[0].celsius
}
