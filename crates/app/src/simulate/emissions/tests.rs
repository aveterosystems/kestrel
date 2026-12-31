//! Emissions in the window. The estimates themselves are tested in the engine.

use gpui::TestAppContext;

use super::{Kind, field_text, margin_text};
use crate::{
    simulate::{Figure, ResultKind, tests_loops::converters},
    workspace::{View, tests::open},
};

#[test]
fn margins_read_with_their_sign() {
    assert_eq!(margin_text(-4.24), "\u{2212}4.2\u{a0}dB");
    assert_eq!(margin_text(12.6), "+13\u{a0}dB");
    assert_eq!(field_text(-22.71), "\u{2212}22.7 dBµV/m");
}

#[gpui::test]
fn each_loop_is_judged_against_the_limit_and_ranked(cx: &mut TestAppContext) {
    let (view, cx) = open(converters(), cx);
    view.update(cx, |w, cx| w.simulate(ResultKind::Emissions, cx));
    cx.run_until_parked();
    view.update(cx, |w, cx| {
        let emitters = &w.simulation.emitters;
        let all = emitters.found.as_ref().unwrap();
        let names: Vec<&str> = all.iter().map(|e| &*e.name).collect();
        assert_eq!(names, ["U1 loop", "U2 loop"]);
        assert!(all.iter().all(|e| e.kind == Kind::Converter));
        // The capacitor of the second is further away, so its loop is larger and comes first.
        let [near, far] = [0, 1].map(|i: usize| all[i].result().unwrap().area);
        assert!(near * 1.5 < far, "{near} and {far} m²");
        assert_eq!(emitters.ranked(), [1, 0]);
        let worst = all[1].worst().unwrap();
        assert!(worst.margin < all[0].worst().unwrap().margin);
        let top = w.design.facts.copper[0];
        let labels: Vec<String> = w.emission_rings(&[top]).into_iter().map(|r| r.label).collect();
        assert!(
            labels.iter().any(|l| l.starts_with("U2 loop") && l.ends_with("worst")),
            "{labels:?}"
        );

        // Figures that can't be are refused, and one that can moves the spectrum.
        w.show_emitter(1, cx);
        assert!(!w.emission_figure_typed(Figure::EmitDuty, "150", cx));
        assert!(!w.emission_figure_typed(Figure::EmitRise, "abc", cx));
        assert!(!w.emission_figure_typed(Figure::CableLength, "-1", cx));
        assert!(w.emission_figure_typed(Figure::EmitAmps, "2 A", cx));
        let louder = w.simulation.emitters.found.as_ref().unwrap()[1].worst().unwrap();
        assert!(
            (worst.margin - louder.margin - 20. * 2f64.log10()).abs() < 0.01,
            "{worst:?} {louder:?}"
        );
        assert_eq!(w.simulation.setup.emissions.sources[0].amps, Some(2.));
        // Taking the figure away goes back to the guess.
        assert!(w.emission_figure_typed(Figure::EmitAmps, "", cx));
        assert!(w.simulation.setup.emissions.sources.is_empty());
    });
    // An edit drops it all, and a look finds it again.
    view.update(cx, |w, cx| {
        w.set_view(View::Board, cx);
        w.simulate(ResultKind::Emissions, cx);
        assert!(w.simulation.emitters.found.is_some());
    });
}
