use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use ecad_model::{LayerId, Point, Side};
use ecad_sim::{Aim, Failure, News};
use gpui::{Entity, TestAppContext, VisualTestContext, px, size};

use crate::{
    design::open::open_design,
    drawings::DrawingId,
    example,
    simulate::{Figure, ResultKind, fields::figure_of, figures::millivolts, signals::Scope},
    workspace::{Selection, View, Workspace, tests::open},
};

fn corpus(at: &str) -> PathBuf {
    let home = std::env::var("ECAD_CORPUS")
        .unwrap_or_else(|_| format!("{}/.cache/ecad-corpus", std::env::var("HOME").unwrap_or_default()));
    Path::new(&home).join(at)
}

/// A copy of one of KiCad's demos in a folder of its own, and the project in it.
pub(super) fn copy_of(folder: &str, project: &str, what: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("ecad-{what}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    // The sheets are in folders of their own.
    let mut copy = std::process::Command::new("cp");
    copy.arg("-R").arg(corpus("kicad/demos").join(folder)).arg(&dir);
    assert!(copy.status().unwrap().success());
    let project = dir.join(folder).join(project);
    (dir, project)
}

/// Answers the question that was asked, if there is one.
pub(super) fn solve(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update(cx, |w, cx| {
        let (setup, study) = w.simulation.question.clone().unwrap();
        let mut solver = ecad_sim::Solver::new(&w.design.board);
        let made = solver.solve(&setup, study, &Aim::default(), &ecad_sim::Control::default(), |_| ());
        let news = made.map_or_else(News::Failed, News::Answer);
        w.hear_from_solver(w.simulation.asked, news, cx);
    });
    cx.run_until_parked();
}

#[test]
fn numbers_keep_three_figures() {
    for (v, wanted) in [
        (0., "0.00"),
        (0.04, "0.040"),
        (4.347, "4.35"),
        (43.47, "43.5"),
        (434.7, "435"),
    ] {
        assert_eq!(figure_of(v), wanted);
    }
    assert_eq!(millivolts(0.000_012_3), "0.012 mV");
    assert_eq!(millivolts(0.), "0.00 mV");
    assert_eq!(millivolts(0.0043), "4.30 mV");
    assert_eq!(millivolts(0.043), "43.0 mV");
    assert_eq!(millivolts(-1.5), "-1.50 V");
}

#[gpui::test]
#[ignore = "needs the corpus"]
fn a_real_board_is_solved_and_its_setup_kept(cx: &mut TestAppContext) {
    let (dir, project) = copy_of("royalblue54L_feather", "RoyalBlue54L-Feather.kicad_pro", "power");
    let d = open_design(&project).unwrap();
    let (view, cx) = open(d, cx);
    view.update(cx, |w, cx| {
        w.simulate(ResultKind::Drop, cx);
        let part = |n: &str| w.design.facts.part_of[n];
        let vdd = w.design.board.net("VDD").unwrap();
        let r = w.simulation.rails.iter().find(|r| r.net == vdd).unwrap();
        // The regulator's coil feeds the net through a jumper.
        assert_eq!(r.source, Some(part("JP1")));
        assert_eq!(r.volts, None);
        let mut loads: Vec<_> = r.loads.iter().map(|p| w.part_reference(*p)).collect();
        loads.sort();
        assert_eq!(loads, ["U1", "U2", "U4", "U6"]);
        assert!(w.simulation.study(ResultKind::Drop).is_none());
        // Before anything is said, the holes that the file leaves out are the smallest the board setup allows.
        let trial = w.simulation.question.as_ref().unwrap().0.clone();
        assert_eq!((trial.copper.unset_hole_mm, trial.loads.len()), (Some(0.2), 4));
        let u1 = part("U1");
        w.figure_typed(Figure::Volts(vdd), "3.3", cx);
        w.figure_typed(Figure::Takes(vdd, u1), "300m", cx);
        // The file has a stand-in for the size of its vias.
        w.figure_typed(Figure::Hole, "0.2", cx);
        let s = &w.simulation.setup;
        let back = |p: &Option<ecad_sim::Pins>| p.as_ref().map(|p| (p.part.clone(), p.net.clone()));
        assert_eq!(back(&s.sources[0].to), Some(("U2".into(), "GND".into())));
        assert_eq!(back(&s.loads[0].to), Some(("U1".into(), "GND".into())));
    });
    solve(&view, cx);
    let setup = view.update(cx, |w, cx| {
        assert_eq!(w.simulation.problems, vec![]);
        let (lost, part, volts) = w.simulation.worst("VDD").unwrap();
        assert_eq!(part, "U1");
        assert!(
            (volts - 3.3).abs() < 1e-6 && lost > 0.0005 && lost < 0.1,
            "{lost} {volts}"
        );
        assert!(w.simulation.shown.is_some());
        let scale = w.simulation.shown.as_ref().unwrap().scale;
        // One way is only part of what is lost there and back.
        assert!(scale.top > 0. && scale.top < lost, "{scale:?} {lost}");
        w.simulate(ResultKind::Heat, cx);
        w.simulation.setup.clone()
    });
    solve(&view, cx);
    view.update(cx, |w, _| {
        let heat = w.simulation.heat.as_ref().unwrap().results.heat.clone().unwrap();
        assert!(heat.from_copper > 0. && heat.hottest[0].celsius > setup.air.ambient_c);
        w.save_setup().unwrap();
    });
    // The loads are saved with the board.
    view.update_in(cx, |w, window, cx| w.run("save", window, cx));
    cx.run_until_parked();
    assert_eq!(open_design(&project).unwrap().setup, setup);
    fs::remove_dir_all(&dir).unwrap();
}

/// Whether the flat board and the one in 3D show results.
pub(super) fn painted(w: &Workspace, cx: &gpui::App) -> [bool; 2] {
    [
        w.board_canvas.read(cx).drawer().painting.is_some(),
        w.board_3d.canvas.read(cx).drawer().painting.is_some(),
    ]
}

#[gpui::test]
fn the_example_is_solved_again_when_a_figure_changes(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    let vdd = view.update(cx, |w, cx| {
        let vdd = w.design.board.net("VDD").unwrap();
        w.simulate(ResultKind::Drop, cx);
        w.show_net_results(vdd, cx);
        vdd
    });
    solve(&view, cx);
    let load = |w: &Workspace| w.design.facts.part_of["U1"];
    let first = view.update(cx, |w, cx| {
        assert_eq!(w.simulation.problems, vec![]);
        assert!(w.simulation.shown.is_some() && w.simulation.question.is_none());
        assert_eq!(painted(w, cx), [true; 2]);
        let power = w.simulation.power.as_ref().unwrap().results.power.clone().unwrap();
        // Each net has its own busiest places, even if every one of them is busier on another.
        for net in ["VDD", "USB.VBUS", "GND"] {
            let net = w.design.board.net(net);
            assert!(power.worst.iter().any(|p| Some(p.net) == net));
        }
        let lost = w.simulation.worst("VDD").unwrap();
        // Something that is no figure changes nothing, and is not asked.
        let u1 = load(w);
        w.figure_typed(Figure::Takes(vdd, u1), "lots", cx);
        assert!(w.simulation.question.is_none());
        // Five times the current loses five times the voltage. All of it, as both supplies share the ground.
        for l in w.simulation.setup.loads.clone() {
            let ecad_sim::Demand::Amps(a) = l.draws else { panic!() };
            let (net, part) = (
                w.design.board.net(&l.from.net).unwrap(),
                w.design.facts.part_of[&*l.from.part],
            );
            w.figure_typed(Figure::Takes(net, part), &(a * 5.).to_string(), cx);
        }
        // Until the new answer comes, the old one is shown as old.
        assert!(w.simulation.is_old(w.simulation.power.as_ref().unwrap(), &w.design));
        lost
    });
    // An answer to a question that has been replaced since is not shown.
    let old = view.update(cx, |w, cx| {
        w.hear_from_solver(w.simulation.asked - 1, News::Failed(Failure::NotSolved), cx);
        w.simulation.problems.is_empty()
    });
    assert!(old);
    solve(&view, cx);
    view.update(cx, |w, cx| {
        let (lost, part, _) = w.simulation.worst("VDD").unwrap();
        assert_eq!(part, first.1);
        assert!((lost / first.0 - 5.).abs() < 0.01, "{lost} {}", first.0);
        assert!(!w.simulation.is_old(w.simulation.power.as_ref().unwrap(), &w.design));
        // Without any figures every part takes the same, which is not kept.
        let u1 = load(w);
        assert!(w.simulation.rail().unwrap().loads.contains(&u1));
        w.simulation.setup.loads.truncate(1);
        let last = w.simulation.setup.loads[0].from.part.clone();
        let last = w.design.facts.part_of[&*last];
        w.figure_typed(Figure::Takes(vdd, last), "", cx);
        assert!(w.simulation.study(ResultKind::Drop).is_none() && w.simulation.setup.loads.is_empty());
        let asked = &w.simulation.question.as_ref().unwrap().0.loads;
        assert!(asked.len() > 1 && asked.iter().all(|l| l.draws == ecad_sim::Demand::Amps(0.1)));
        w.set_view(View::Board, cx);
        assert!(w.simulation.shown.is_none());
        assert_eq!(painted(w, cx), [false; 2]);
    });
}

#[gpui::test]
fn a_net_without_currents_says_what_it_would_lose(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |w, cx| {
        w.simulation.setup.loads.clear();
        let vdd = w.design.board.net("VDD").unwrap();
        w.simulate(ResultKind::Drop, cx);
        w.show_net_results(vdd, cx);
    });
    solve(&view, cx);
    let (first, part) = view.update(cx, |w, cx| {
        assert_eq!(w.simulation.problems, vec![]);
        // It is on the board and in the panel, but nothing passes or fails by it and nothing of it is saved.
        assert_eq!(painted(w, cx), [true; 2]);
        assert!(w.simulation.worst("VDD").is_none() && w.simulation.setup.loads.is_empty());
        let answer = w.simulation.power.as_ref().unwrap();
        let (lost, part, _) = answer.worst("VDD").unwrap();
        assert!(answer.is_trial && lost > 0.);
        // One part with a current of its own ends the trial.
        let (vdd, at) = (w.simulation.net.unwrap(), w.design.facts.part_of[&*part]);
        w.figure_typed(Figure::Takes(vdd, at), "0.1", cx);
        (lost, part)
    });
    solve(&view, cx);
    view.update(cx, |w, _| {
        let (lost, only, _) = w.simulation.worst("VDD").unwrap();
        assert_eq!(only, part);
        // Alone it loses less, as nothing else goes the same way.
        assert!(lost < first, "{lost} {first}");
    });
}

#[gpui::test]
fn a_figure_typed_in_the_panel_reaches_the_solver(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(1200.)));
    let what = view.update(cx, |w, cx| {
        w.simulate(ResultKind::Drop, cx);
        let vdd = w.design.board.net("VDD").unwrap();
        w.show_net_results(vdd, cx);
        Figure::Takes(vdd, w.design.facts.part_of["U2"])
    });
    cx.run_until_parked();
    let draws = |w: &Workspace| {
        let mut l = w.simulation.setup.loads.iter().filter(|l| l.from.net == "VDD");
        l.find(|l| l.from.part == "U2").map(|l| l.draws)
    };
    assert_eq!(view.read_with(cx, |w, _| draws(w)), None);
    view.update_in(cx, |w, window, cx| {
        let field = w.simulation.fields[&what].input.clone();
        field.update(cx, |f, cx| f.focus(window, cx));
    });
    cx.simulate_input("25m");
    // Half of a number is a number too, so none counts before it is entered.
    assert_eq!(view.read_with(cx, |w, _| draws(w)), None);
    cx.simulate_keystrokes("enter");
    view.update(cx, |w, _| {
        assert_eq!(draws(w), Some(ecad_sim::Demand::Amps(0.025)));
        assert_eq!(w.simulation.question.as_ref().unwrap().0, w.simulation.setup);
        assert!(!w.simulation.fields[&what].wrong);
    });
    // What cannot be used is marked, and the last good figure stays.
    cx.simulate_input("x");
    cx.simulate_keystrokes("enter");
    view.update(cx, |w, _| {
        assert_eq!(draws(w), Some(ecad_sim::Demand::Amps(0.025)));
        assert!(w.simulation.fields[&what].wrong);
    });
    // Leaving the box shows the figure that counts again, and leaving it with a good one takes that.
    let words = |w: &Workspace, cx: &gpui::App| w.simulation.fields[&what].input.read(cx).value().to_string();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
    view.update(cx, |w, cx| {
        assert_eq!(
            (draws(w), words(w, cx)),
            (Some(ecad_sim::Demand::Amps(0.025)), "0.025".into())
        );
        assert!(!w.simulation.fields[&what].wrong);
    });
    view.update_in(cx, |w, window, cx| {
        let field = w.simulation.fields[&what].input.clone();
        field.update(cx, |f, cx| {
            f.set_value("30m", window, cx);
            f.focus(window, cx);
        });
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
    view.update(cx, |w, _| assert_eq!(draws(w), Some(ecad_sim::Demand::Amps(0.03))));
}

#[gpui::test]
fn the_board_answers_the_pointer(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    let vdd = view.update(cx, |w, cx| {
        w.simulate(ResultKind::Drop, cx);
        let vdd = w.design.board.net("VDD").unwrap();
        w.show_net_results(vdd, cx);
        vdd
    });
    solve(&view, cx);
    view.update(cx, |w, cx| {
        let place = |w: &Workspace, name: &str, net: &str| {
            let f = &w.design.board.footprints[w.design.facts.part_of[name]];
            let net = w.design.board.net(net).unwrap();
            let pad = f.pads.iter().find(|p| p.net == net).unwrap();
            Point::new(f.place.at.x + pad.at.x, f.place.at.y + pad.at.y)
        };
        let top = w.design.copper_at(LayerId(0)).unwrap();
        w.set_layer(top, cx);
        // The voltage at a pin of the last part, which the setup says loses the most.
        w.pointer.spot = Some((DrawingId::Board, place(w, "J5", "VDD")));
        let said: f64 = w.results_note(cx).unwrap().name.trim_end_matches(" V").parse().unwrap();
        let lost = w.simulation.worst("VDD").unwrap().0;
        assert!((3.3 - said - lost).abs() < 2e-4, "{said} {lost}");
        // The board itself, beside the copper of this net.
        w.pointer.spot = Some((DrawingId::Board, Point::mm(-5., -5.)));
        assert!(w.results_note(cx).is_none());
        // A part that is on the net joins its loads once, one that is not only says so.
        let c1 = w.design.facts.part_of["C1"];
        let at = place(w, "C1", "VDD");
        w.results_click(w.board_thing_at(at, cx), cx);
        w.results_click(w.board_thing_at(at, cx), cx);
        let loads = |w: &Workspace| w.simulation.rails.iter().find(|r| r.net == vdd).unwrap().loads.clone();
        assert_eq!(loads(w).iter().filter(|p| **p == c1).count(), 1);
        let (before, at) = (loads(w).len(), place(w, "J3", "GND"));
        w.results_click(w.board_thing_at(at, cx), cx);
        assert_eq!(loads(w).len(), before);
        w.simulate(ResultKind::Heat, cx);
        w.results_click(w.board_thing_at(at, cx), cx);
        assert_eq!(w.warm_parts()[0], w.design.facts.part_of["J3"]);
    });
}

#[gpui::test]
fn a_place_is_named_after_the_part_on_its_side(cx: &mut TestAppContext) {
    let mut d = example::design();
    let [top, below] = ["U1", "U2"].map(|p| d.facts.part_of[p]);
    let parts = Arc::make_mut(&mut d.board.footprints);
    let mut turned = (*parts[top]).clone();
    turned.side = Side::Bottom;
    let at = turned.place.at;
    parts[below] = turned.into();
    let layers = ["F.Cu", "B.Cu"].map(|l| d.board.layer(l));
    let (view, cx) = open(d, cx);
    view.read_with(cx, |w, _| {
        let near = layers.map(|l| w.near_part(at, l));
        assert_eq!(near, [top, below].map(|p| format!(" near {}", w.part_reference(p))));
    });
}

#[gpui::test]
fn a_long_list_shows_its_start_and_what_matters(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |w, cx| {
        let (few, more) = w.first_few("rails", (0..20).collect(), |i| i == 15, cx);
        assert_eq!(few, [0, 1, 2, 3, 4, 5, 6, 7, 15]);
        assert!(more.is_some());
        w.simulation.all.insert("rails");
        let (all, fewer) = w.first_few("rails", (0..20).collect(), |_| false, cx);
        assert_eq!((all.len(), fewer.is_some()), (20, true));
        let (short, none) = w.first_few("warm", vec![1, 2], |_: i32| false, cx);
        assert_eq!((short.len(), none.is_some()), (2, false));
    });
}

#[gpui::test]
fn no_result_outlives_an_edit(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |w, cx| w.simulate(ResultKind::Drop, cx));
    solve(&view, cx);
    view.update(cx, |w, cx| {
        w.simulate(ResultKind::Signals, cx);
        w.set_scope(Scope::Line, cx);
    });
    cx.run_until_parked();
    let chosen = view.update_in(cx, |w, window, cx| {
        assert!(w.simulation.power.is_some() && w.simulation.lines.found.is_some());
        assert_eq!(painted(w, cx), [true; 2]);
        let chosen = w.simulation.lines.chosen;
        w.set_view(View::Board, cx);
        let free = w.design.board.footprints.iter().position(|f| !f.locked).unwrap();
        w.select(Selection::Parts(vec![free]), false, cx);
        w.run("rotate", window, cx);
        assert!(w.simulation.power.is_none() && w.simulation.lines.found.is_none());
        assert!(w.simulation.lines.look.is_none() && w.simulation.lines.verdicts.is_empty());
        assert_eq!(painted(w, cx), [false; 2]);
        // Looked at again before the board has caught up, it is worked out for the board as it is now.
        w.simulate(ResultKind::Signals, cx);
        assert!(w.simulation.lines.step.is_some());
        chosen
    });
    cx.run_until_parked();
    view.update(cx, |w, cx| {
        assert_eq!(w.simulation.lines.found.as_ref().map(|f| f.signal), chosen);
        assert_eq!(painted(w, cx), [true; 2]);
        w.simulate(ResultKind::Drop, cx);
        assert!(w.simulation.question.is_some());
    });
}
