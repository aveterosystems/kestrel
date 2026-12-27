//! Undo and redo from a box of the Simulation panel.

use gpui::{TestAppContext, VisualTestContext, px, size};

use super::{Figure, ResultKind};
use crate::{example, keys::stroke, workspace::tests::open};

#[gpui::test]
fn undo_straight_after_enter_is_about_the_loads(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(1200.)));
    let what = view.update(cx, |w, cx| {
        w.simulate(ResultKind::Drop, cx);
        let vdd = w.design.board.net("VDD").unwrap();
        w.show_net_results(vdd, cx);
        Figure::Takes(vdd, w.design.facts.part_of["U1"])
    });
    cx.run_until_parked();
    let press = |cx: &mut VisualTestContext, id: &'static str| {
        let key = view.read_with(cx, |this, _| this.keys.of(id)[0].clone());
        cx.simulate_keystrokes(&stroke(&key));
        cx.run_until_parked();
    };
    // What the loads say, and what the box says.
    let now = |cx: &VisualTestContext| {
        view.read_with(cx, |w, cx| {
            let mut loads = w.simulation.setup.loads.iter();
            let load = loads.find(|l| l.from.net == "VDD" && l.from.part == "U1").unwrap();
            let ecad_sim::Demand::Amps(amps) = load.draws else {
                panic!()
            };
            (amps, w.simulation.fields[&what].input.read(cx).value().to_string())
        })
    };
    let first = now(cx);
    view.update_in(cx, |w, window, cx| {
        w.simulation.fields[&what].input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
    });
    for typed in ["1.5", "2.5"] {
        cx.simulate_input(typed);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
    }
    assert_eq!(now(cx), (2.5, "2.5".into()));
    press(cx, "undo");
    assert_eq!(now(cx), (1.5, "1.5".into()));
    // The keyboard stays in the box, so one step follows another.
    press(cx, "undo");
    assert_eq!(now(cx), first);
    press(cx, "redo");
    assert_eq!(now(cx), (1.5, "1.5".into()));
    cx.simulate_input("3");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(now(cx), (3., "3".into()));
}
