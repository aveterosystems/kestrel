//! Supplies and loads: each change of them is a step, and they're saved with the board, whoever has set them.

use ecad_actions::loads::loads_of;
use ecad_sim::{Demand, Loads};
use serde_json::{Value, json};

use super::{
    proposing::{propose_after, show},
    recovery::{copies, opened, wait},
    *,
};
use crate::{design::setup_file, proposals::TRYING};

/// Two ampere from the connector to the resistor.
fn two_ampere() -> (&'static str, Value) {
    let loads = json!([
        { "part": "J1", "net": "OUT", "volts": 5, "source": "user" },
        { "part": "R1", "net": "OUT", "amps": 2, "source": "assistant", "why": "its rating" },
    ]);
    ("set_loads", json!({ "loads": loads }))
}

/// Types that the resistor takes so much from the connector.
fn draw(amps: f64, view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update(cx, |this, cx| {
        let part = |name: &str| this.design.facts.part_of[name];
        let (net, from, to) = (this.design.board.net("OUT").unwrap(), part("J1"), part("R1"));
        let rail = ecad_needs::Rail {
            net,
            volts: Some(5.),
            source: Some(from),
            loads: vec![to],
        };
        this.change_setup(cx, |s| {
            s.feed(net, from, 5.);
            s.draw(&rail, to, Some(Demand::Amps(amps)));
        });
    });
    cx.run_until_parked();
}

/// The amps of all loads in the window, which its board and its setup have to agree on.
fn drawn(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<f64> {
    view.read_with(cx, |this, _| {
        let loads = loads_of(&this.design.board);
        assert_eq!(loads, this.simulation.setup.loads());
        amps(&loads)
    })
}

fn amps(loads: &Loads) -> Vec<f64> {
    let amps = |load: &ecad_sim::Load| match load.draws {
        Demand::Amps(amps) => amps,
        Demand::Watts(_) => panic!("watts"),
    };
    loads.loads.iter().map(amps).collect()
}

/// The same in the files of the project.
fn saved(file: &Copy) -> Vec<f64> {
    amps(&open_design(&file.path()).unwrap().setup.loads())
}

#[gpui::test]
fn a_load_is_a_step_and_is_saved_with_the_board(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    draw(1., &view, cx);
    draw(2., &view, cx);
    assert_eq!(drawn(&view, cx), [2.]);
    run(&view, cx, "undo");
    assert_eq!(drawn(&view, cx), [1.]);
    run(&view, cx, "undo");
    assert!(drawn(&view, cx).is_empty());
    run(&view, cx, "redo");
    assert_eq!(drawn(&view, cx), [1.]);
    // Where the loads are typed, too. Nothing else of the board can be changed there.
    view.update(cx, |this, cx| this.set_view(View::Simulate, cx));
    run(&view, cx, "undo");
    assert!(drawn(&view, cx).is_empty());
    view.read_with(cx, |this, _| assert!(this.why_not("rotate").is_some()));
    run(&view, cx, "redo");
    assert_eq!(drawn(&view, cx), [1.]);
    // The air is no part of the board, and is written by itself.
    view.update(cx, |this, cx| {
        this.change_setup(cx, |s| s.setup.air.ambient_c = 40.);
        assert!(this.has_changes());
        this.save_setup().unwrap();
    });
    assert!(saved(&file).is_empty());
    run(&view, cx, "save");
    view.read_with(cx, |this, _| assert!(!this.has_changes()));
    assert_eq!(saved(&file), [1.]);
    assert_eq!(open_design(&file.path()).unwrap().setup.air.ambient_c, 40.);
}

#[gpui::test]
fn loads_come_back_after_the_program_stopped(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    draw(1.5, &view, cx);
    wait(cx);
    assert_eq!(copies(&file), 1);
    assert!(!setup_file::beside(&file.path()).exists());
    view.update_in(cx, |_, window, _| window.remove_window());
    drop(view);
    cx.run_until_parked();
    let (view, cx) = opened(&file, file.path(), cx);
    cx.simulate_prompt_answer("Restore");
    cx.run_until_parked();
    assert_eq!(drawn(&view, cx), [1.5]);
    run(&view, cx, "save");
    assert_eq!(saved(&file), [1.5]);
}

#[gpui::test]
fn loads_come_with_a_proposal_and_go_with_it(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    propose_after(&[two_ampere()], &view, cx);
    assert_eq!(drawn(&view, cx), [2.]);
    // While it's on show nothing can be typed over it.
    draw(3., &view, cx);
    assert_eq!((drawn(&view, cx), said(&view, cx)), (vec![2.], TRYING.to_owned()));
    show(&view, cx, false);
    assert!(drawn(&view, cx).is_empty());
    show(&view, cx, true);
    view.update(cx, |this, cx| this.reject_proposal(cx));
    cx.run_until_parked();
    assert!(drawn(&view, cx).is_empty() && !setup_file::beside(&file.path()).exists());
    view.read_with(cx, |this, _| assert!(!this.has_changes()));

    propose_after(&[two_ampere(), ("route_nets", json!({}))], &view, cx);
    view.update(cx, |this, cx| this.accept_proposal(cx));
    cx.run_until_parked();
    assert_eq!(drawn(&view, cx), [2.]);
    run(&view, cx, "undo");
    assert!(drawn(&view, cx).is_empty());
    run(&view, cx, "redo");
    run(&view, cx, "save");
    assert_eq!(saved(&file), [2.]);
    let setup = open_design(&file.path()).unwrap().setup;
    assert_eq!(setup.loads[0].basis.in_words(), "Assumed: its rating");
}
