//! The air round the board and the copper on it, as they are set in the panel.

use ecad_sim::{OuterCopper, WindFrom};
use gpui::TestAppContext;

use crate::{
    example,
    simulate::{Figure, ResultKind, tests::solve},
    workspace::{Workspace, tests::open},
};

#[gpui::test]
fn moving_air_and_plating_cool_the_board(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    let mut hottest = |set: fn(&mut Workspace, &mut gpui::Context<Workspace>)| {
        view.update(cx, |w, cx| {
            w.simulate(ResultKind::Heat, cx);
            set(w, cx);
        });
        solve(&view, cx);
        view.read_with(cx, |w, _| {
            assert_eq!(w.simulation.problems, vec![]);
            w.simulation
                .heat
                .as_ref()
                .unwrap()
                .results
                .heat
                .as_ref()
                .unwrap()
                .hottest[0]
                .celsius
        })
    };
    let still = hottest(|_, _| {});
    let windy = hottest(|w, cx| {
        for wrong in ["-1", "fast", "31"] {
            w.figure_typed(Figure::Wind, wrong, cx);
            assert_eq!(w.simulation.setup.air.speed, 0.);
        }
        w.figure_typed(Figure::Wind, "2 m/s", cx);
        assert_eq!(w.simulation.setup.air.speed, 2.);
    });
    assert!(windy < still - 1., "{still} and {windy}");
    let [left, right] = [
        hottest(|w, cx| w.change_setup(cx, |s| s.setup.air.wind_from = Some(WindFrom::Left))),
        hottest(|w, cx| w.change_setup(cx, |s| s.setup.air.wind_from = Some(WindFrom::Right))),
    ];
    assert!((left - right).abs() > 0.1, "{left} and {right}");
    let again = hottest(|w, cx| w.figure_typed(Figure::Wind, "", cx));
    assert!((again - still).abs() < 0.2, "{still} and {again}");
    let plated = hottest(|w, cx| w.change_setup(cx, |s| s.setup.copper.outer = Some(OuterCopper::Foil)));
    assert!(plated < again, "{again} and {plated}");
}

#[gpui::test]
fn the_limit_judges_the_answer_there_is(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |w, cx| w.simulate(ResultKind::Heat, cx));
    solve(&view, cx);
    view.update(cx, |w, cx| {
        let design = w.design.clone();
        let part = w.simulation.setup.parts[0].part.clone();
        let verdict = |w: &Workspace| {
            let warmth = w
                .simulation
                .part_warmth(&design, &part)
                .expect("the answer still holds");
            (warmth.limit, warmth.keeps_cool)
        };
        assert_eq!(verdict(w).0, 85.);
        for wrong in ["-1", "warm", "301"] {
            w.figure_typed(Figure::BoardLimit, wrong, cx);
            assert_eq!(w.simulation.setup.board_limit_c, None);
        }
        let asked = w.simulation.asked;
        w.figure_typed(Figure::BoardLimit, "0", cx);
        assert_eq!(verdict(w), (0., Some(false)));
        w.figure_typed(Figure::BoardLimit, "300", cx);
        assert_eq!(verdict(w), (300., Some(true)));
        assert_eq!(w.simulation.asked, asked, "nothing has to be worked out again");
        w.figure_typed(Figure::BoardLimit, "", cx);
        assert_eq!(verdict(w).0, 85.);
    });
}
