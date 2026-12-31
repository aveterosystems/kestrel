//! Emissions in the window. The estimates themselves are tested in the engine.

use gpui::TestAppContext;

use super::{Kind, field_text, margin_text};
use crate::{
    drawings::DrawingId,
    simulate::{Figure, ResultKind, tests_loops::converters},
    workspace::{View, Workspace, tests::open},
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

/// The window with the loops of two converters, in 3D or not.
fn shown(cx: &mut TestAppContext) -> (gpui::Entity<Workspace>, &mut gpui::VisualTestContext) {
    let (view, cx) = open(converters(), cx);
    view.update(cx, |w, cx| w.simulate(ResultKind::Emissions, cx));
    cx.run_until_parked();
    (view, cx)
}

fn is_painted(w: &Workspace, cx: &gpui::App) -> [bool; 3] {
    let solid = w.board_3d.canvas.read(cx).drawer();
    let flat = w.board_canvas.read(cx).drawer();
    [flat.painting.is_some(), solid.painting.is_some(), solid.veils.is_some()]
}

#[gpui::test]
fn the_field_over_the_board_follows_its_height_and_side(cx: &mut TestAppContext) {
    let (view, cx) = shown(cx);
    let first = view.update(cx, |w, cx| {
        assert_eq!(is_painted(w, cx), [true, false, true]);
        let field = w.simulation.emitters.field.as_ref().unwrap();
        assert!((field.height() - 5e-3).abs() < 1e-9 && !field.is_below());
        let (at, strongest) = field.strongest();
        // Over the loop between U1 at 10 mm and its capacitor 3 mm to the left.
        assert!(
            (6e6..11e6).contains(&(at.x as f64)) && (12e6..17e6).contains(&(at.y as f64)),
            "{at:?}"
        );
        let there = field.at(at).unwrap();
        assert!(
            (there - strongest).abs() < 0.2,
            "{there} {strongest} {} ms",
            field.seconds * 1e3
        );
        // The colours end at a round number that is just over it.
        let scale = &w.simulation.shown.as_ref().unwrap().scale;
        assert!(scale.top >= strongest && scale.top - strongest < 5. && scale.top % 5. == 0.);
        w.pointer.spot = Some((DrawingId::Board, at));
        let note = w.results_note(cx).unwrap();
        assert!(
            note.name.ends_with("dBµA/m") && note.about == "5.0 mm over the board",
            "{}",
            note.about
        );

        // What the loop's own copper can't answer is refused.
        let heights = w.simulation.emitters.chosen().unwrap().heights().unwrap();
        for refused in ["0.1", "500", "-3", "high", ""] {
            assert!(!w.emission_figure_typed(Figure::FieldHeight, refused, cx), "{refused}");
        }
        let lowest = format!("{} mm", (heights.start() * 1e5).round() / 100.);
        assert!(w.emission_figure_typed(Figure::FieldHeight, &lowest, cx));
        strongest
    });
    cx.run_until_parked();
    let near = view.update(cx, |w, cx| {
        let near = w.simulation.emitters.field.as_ref().unwrap().strongest().1;
        assert!(near > first + 6., "{near} {first}");
        // Through the plane there is less of it.
        w.change_air(cx, |air| (air.below, air.height) = (true, 5e-3));
        // While that is worked out, the last picture stays, and only the last of these is made after it.
        assert_eq!(is_painted(w, cx), [true, false, true]);
        for height in [3e-3, 4e-3, 5e-3] {
            w.change_air(cx, |air| air.height = height);
        }
        near
    });
    cx.run_until_parked();
    view.update(cx, |w, _| {
        let field = w.simulation.emitters.field.as_ref().unwrap();
        assert!(field.is_below() && (field.height() - 5e-3).abs() < 1e-9);
        assert!(field.strongest().1 < near);
        assert!(w.board_shows.flipped, "it is seen from its own side");
    });
}

#[gpui::test]
fn the_field_and_the_pattern_go_one_by_one(cx: &mut TestAppContext) {
    let (view, cx) = shown(cx);
    let words = view.update(cx, |w, cx| {
        w.change_air(cx, |air| air.near = false);
        w.pattern_words().unwrap()
    });
    // As the panel has it.
    cx.run_until_parked();
    view.update(cx, |w, cx| {
        let worst = w.simulation.emitters.chosen().unwrap().worst().unwrap();
        assert_eq!(words, format!("Up to {} at 3 m", field_text(worst.field)));
        // Without the field the current in the copper shows, and the pattern alone is in the air.
        assert_eq!(is_painted(w, cx), [true, true, true]);
        assert!(!w.shows_field());
        w.change_air(cx, |air| air.pattern = false);
    });
    cx.run_until_parked();
    view.update(cx, |w, cx| {
        assert_eq!(is_painted(w, cx), [true, true, false]);
        w.change_air(cx, |air| air.near = true);
    });
    cx.run_until_parked();
    view.update(cx, |w, cx| {
        assert_eq!(is_painted(w, cx), [true, false, true]);
        // Another view has neither, and here again both are.
        w.set_view(View::Board, cx);
        assert_eq!(is_painted(w, cx), [false, false, false]);
        w.set_view(View::Simulate, cx);
    });
    cx.run_until_parked();
    view.update(cx, |w, cx| {
        assert_eq!(is_painted(w, cx), [true, false, true]);
    });
}

#[gpui::test]
fn the_field_follows_the_current_and_the_source(cx: &mut TestAppContext) {
    let (view, cx) = shown(cx);
    let strongest = |w: &Workspace| w.simulation.emitters.field.as_ref().unwrap().strongest();
    view.update(cx, |w, cx| {
        assert!(w.emission_figure_typed(Figure::EmitAmps, "1", cx));
    });
    cx.run_until_parked();
    let one = view.update(cx, |w, cx| {
        assert!(w.emission_figure_typed(Figure::EmitAmps, "2", cx));
        strongest(w).1
    });
    cx.run_until_parked();
    view.update(cx, |w, cx| {
        assert!((strongest(w).1 - one - 20. * 2f64.log10()).abs() < 1e-6);
        w.show_emitter(1, cx);
    });
    cx.run_until_parked();
    view.update(cx, |w, cx| {
        let (at, _) = strongest(w);
        assert!((31e6..42e6).contains(&(at.x as f64)), "{at:?}");
        // An edit takes it all away, and what the user chose to see stays.
        w.change_air(cx, |air| air.height = 3e-3);
        w.results_are_old(cx);
        assert_eq!(is_painted(w, cx), [false, false, false]);
        assert!(!w.shows_field());
        assert_eq!(w.simulation.emitters.air.height, 3e-3);
    });
}
