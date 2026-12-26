//! Heatsinks described in the panel.

use std::sync::Arc;

use ecad_model::{Fill, Layer, LayerId, LayerKind, LineStyle, NetId, Point, Shape, ShapeKind, Side};
use ecad_sim::{NoSink, SinkHeat, SinkKind};
use gpui::{Context, TestAppContext};

use crate::{
    design::Design,
    example,
    simulate::{Figure, ResultKind, SinkFigure, tests::solve},
    workspace::{Workspace, tests::open},
};

/// The example, with the body of its coil drawn.
fn with_outline() -> Design {
    let mut design = example::design();
    let fab = LayerId(design.board.layers.len() as u8);
    Arc::make_mut(&mut design.board.layers).push(Layer {
        name: "F.Fab".into(),
        title: None,
        kind: LayerKind::Fab,
        side: Side::Top,
    });
    let coil = design.facts.part_of["L2"];
    let coil = &mut Arc::make_mut(&mut design.board.footprints)[coil];
    Arc::make_mut(coil).shapes.push(Shape {
        kind: ShapeKind::Rect {
            a: Point::mm(-2., -2.),
            b: Point::mm(2., 2.),
            radius: 0,
        },
        width: 0,
        style: LineStyle::Solid,
        fill: Fill::None,
        layer: fab,
        net: NetId::NONE,
        src: None,
    });
    design
}

#[gpui::test]
fn a_part_without_a_body_outline_is_told_so(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |w, cx| {
        w.simulate(ResultKind::Heat, cx);
        let part = w.design.facts.part_of["L2"];
        w.add_sink(part, cx);
        w.describe_sink(part, true, cx);
        enter(w, part, &[(SinkFigure::ToAir, "20"), (SinkFigure::Pad, "0")], cx);
    });
    solve(&view, cx);
    view.read_with(cx, |w, _| assert_eq!(found(w), Err(NoSink::NoBody)));
}

#[gpui::test]
fn a_part_with_a_power_is_given_a_heatsink(cx: &mut TestAppContext) {
    let (view, cx) = open(with_outline(), cx);
    let part = view.update(cx, |w, cx| {
        w.simulate(ResultKind::Heat, cx);
        let part = w.design.facts.part_of["L2"];
        w.figure_typed(Figure::Watts(part), "", cx);
        assert!(!w.can_have_sink().contains(&part));
        w.figure_typed(Figure::Watts(part), "1", cx);
        assert!(w.can_have_sink().contains(&part));
        w.add_sink(part, cx);
        assert!(!w.can_have_sink().contains(&part) && w.parts_with_sink() == [part]);
        part
    });
    solve(&view, cx);
    let without = view.update(cx, |w, cx| {
        assert_eq!(w.simulation.problems, vec![]);
        for (which, wrong) in [
            (SinkFigure::Fins, "1"),
            (SinkFigure::Fins, "4.5"),
            (SinkFigure::Width, "0"),
            (SinkFigure::Pad, "-1"),
            (SinkFigure::Height, "tall"),
        ] {
            assert!(!w.sink_figure_typed(part, which, wrong, cx), "{wrong}");
            assert_eq!(w.sink_figure(part, which), None);
        }
        enter(
            w,
            part,
            &[
                (SinkFigure::Length, "15"),
                (SinkFigure::Width, "15"),
                (SinkFigure::Height, "10"),
                (SinkFigure::Base, "2"),
                (SinkFigure::Fins, "5"),
                (SinkFigure::FinWidth, "1"),
            ],
            cx,
        );
        // Nobody knows the pad but the user.
        assert!(!w.sink_on(part).unwrap().is_complete());
        enter(w, part, &[(SinkFigure::Pad, "2")], cx);
        assert!(w.simulation.unsaved && w.sink_on(part).unwrap().is_complete());
        warmth(w)
    });
    solve(&view, cx);
    view.update(cx, |w, cx| {
        assert_eq!(w.simulation.problems, vec![]);
        assert!(found(w).unwrap().watts > 0. && warmth(w) < without);
        w.describe_sink(part, true, cx);
        assert_eq!(w.sink_figure(part, SinkFigure::Pad), Some(2.));
        enter(w, part, &[(SinkFigure::ToAir, "20"), (SinkFigure::AtRise, "50")], cx);
        assert!(matches!(w.sink_on(part).unwrap().kind, SinkKind::Rated(_)));
    });
    solve(&view, cx);
    view.update(cx, |w, cx| {
        assert!(found(w).unwrap().watts > 0.);
        w.remove_sink(part, cx);
        assert!(w.simulation.setup.heatsinks.is_empty());
    });
}

fn enter(w: &mut Workspace, part: usize, figures: &[(SinkFigure, &str)], cx: &mut Context<Workspace>) {
    for (which, typed) in figures {
        assert!(w.sink_figure_typed(part, *which, typed, cx), "{which:?}");
    }
}

fn warmth(w: &Workspace) -> f64 {
    let heat = w.simulation.heat.as_ref().unwrap().results.heat.as_ref().unwrap();
    heat.parts.iter().find(|p| p.part == "L2").unwrap().hottest
}

fn found(w: &Workspace) -> Result<SinkHeat, NoSink> {
    let heat = w.simulation.heat.as_ref().unwrap().results.heat.as_ref().unwrap();
    heat.sinks[0].found
}
