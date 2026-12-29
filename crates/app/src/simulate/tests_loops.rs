//! Switching loops in the window. How large they are is tested in the engine.

use ecad_edit::{Command, Item};
use ecad_model::{NetId, Schematic};
use ecad_render::Item as Drawn;
use gpui::TestAppContext;

use super::ResultKind;
use crate::{
    design::Design,
    simulate::tests::painted,
    workspace::{View, tests::open},
};

/// Two buck converters. The input capacitor of the second is further away from it.
pub(crate) fn converters() -> Design {
    let all = one(1, 10.0, 3.0) + &one(2, 40.0, 7.0);
    let board = format!(
        r#"(kicad_pcb (version 20241229) (generator "test") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (setup (stackup (layer "F.Cu" (type "copper") (thickness 0.035))
            (layer "dielectric 1" (type "core") (thickness 1.51) (material "FR4") (epsilon_r 4.5) (loss_tangent 0.02))
            (layer "B.Cu" (type "copper") (thickness 0.035))))
        (net 0 "") (net 1 "GND") (net 2 "+12V") (net 3 "SW1") (net 4 "SW2") (net 5 "+5V") (net 6 "+3V3") (net 7 "+24V")
        (gr_rect (start 0 0) (end 60 30) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts")) {all})"#
    );
    let path = std::env::temp_dir().join(format!("ecad-loops-{:?}.kicad_pcb", std::thread::current().id()));
    std::fs::write(&path, board).unwrap();
    let board = ecad_kicad::load_board(&path).unwrap().board;
    std::fs::remove_file(path).unwrap();
    Design::new(board, Schematic::default())
}

fn one(number: usize, x: f64, away: f64) -> String {
    let (supply, switch, out) = ([2, 7][number - 1], number + 2, number + 4);
    let names = ["", "GND", "+12V", "SW1", "SW2", "+5V", "+3V3", "+24V"];
    let part = |name: String, library: &str, value: &str, x: f64, pads: &[(&str, usize, f64)]| {
        let pads = (1..).zip(pads).map(|(i, &(function, net, y))| {
            let name = names[net];
            format!(
                r#"(pad "{i}" smd rect (at 0 {y}) (size 0.8 0.6) (layers "F.Cu") (net {net} "{name}")
                (pinfunction "{function}") (pintype "passive"))"#
            )
        });
        let pads: String = pads.collect();
        format!(
            r#"(footprint "{library}" (layer "F.Cu") (uuid "{name}") (at {x} 15)
            (property "Reference" "{name}" (at 0 0) (layer "F.SilkS")) (property "Value" "{value}" (at 0 0) (layer "F.Fab"))
            {pads})"#
        )
    };
    let track = |y: f64, net: usize| {
        format!(
            r#"(segment (start {x} {y}) (end {} {y}) (width 0.4) (layer "F.Cu") (net {net}) (uuid "t{number}{net}"))"#,
            x - away
        )
    };
    let chip = [("VIN", supply, -1.0), ("GND", 1, 0.0), ("SW", switch, 1.0)];
    [
        part(format!("U{number}"), "Lib:Buck", "Buck", x, &chip),
        part(
            format!("C{number}"),
            "Device:C",
            "10u",
            x - away,
            &[("1", supply, -1.0), ("2", 1, 0.0)],
        ),
        part(
            format!("L{number}"),
            "Device:L",
            "4.7u",
            x + 5.0,
            &[("1", switch, -1.0), ("2", out, 1.0)],
        ),
        track(14.0, supply),
        track(15.0, 1),
    ]
    .concat()
}

#[gpui::test]
fn each_loop_is_worked_out_and_shown_on_the_board(cx: &mut TestAppContext) {
    let (view, cx) = open(converters(), cx);
    view.update(cx, |w, cx| {
        assert!(w.simulation.loops.found.is_none());
        w.simulate(ResultKind::Loops, cx);
        assert!(w.simulation.loops.step.is_some());
    });
    cx.run_until_parked();
    let near = view.update(cx, |w, cx| {
        let all = w.simulation.loops.found.as_ref().unwrap();
        let names: Vec<&str> = all.iter().map(|f| &*f.name).collect();
        assert_eq!((names, w.simulation.loops.step), (vec!["U1", "U2"], None));
        let [near, far] = [0, 1].map(|i: usize| all[i].result().unwrap().henries);
        assert!(near * 1.5 < far, "{near} and {far} H");
        assert_eq!(painted(w, cx), [true; 2]);
        // The part that switches has the figure, and the capacitor all of the current.
        let top = w.design.facts.copper[0];
        let labels = |w: &crate::workspace::Workspace| w.loop_rings(&[top]).into_iter().map(|r| r.label).collect();
        let first: Vec<String> = labels(w);
        assert!(first[0].starts_with("U1 ") && first[0].ends_with("nH"), "{first:?}");
        assert_eq!(first[1], "C1 100 %");
        assert!(w.loop_rings(&[]).is_empty(), "a layer that is hidden has none");
        // A click on a part of the other one goes there, and one beside both stays.
        let part = w.design.facts.part_of["C2"];
        w.results_click(Some(Drawn::Footprint(part as u32)), cx);
        assert_eq!(w.simulation.loops.chosen, 1);
        w.results_click(None, cx);
        assert_eq!(w.simulation.loops.chosen, 1);
        let second: Vec<String> = labels(w);
        assert!(second[0].starts_with("U2 "), "{second:?}");
        near
    });
    // Nothing is worked out twice, but an edit drops all of it, and a look finds it again.
    view.update(cx, |w, cx| {
        w.simulate(ResultKind::Heat, cx);
        w.simulate(ResultKind::Loops, cx);
        assert!(w.simulation.loops.found.is_some() && w.simulation.loops.step.is_none());
        w.set_view(View::Board, cx);
        let supply = w.design.board.net("+12V").unwrap();
        let track = w.design.board.tracks.iter().position(|t| t.net == supply).unwrap();
        let items = vec![Item::Track(track as u32)];
        assert!(w.edit(&Command::Delete { items }, cx).is_some());
        assert!(w.simulation.loops.found.is_none());
        w.simulate(ResultKind::Loops, cx);
    });
    cx.run_until_parked();
    view.update(cx, |w, cx| {
        let loops = &w.simulation.loops;
        assert_eq!(loops.chosen, 1);
        let all = loops.found.as_ref().unwrap();
        assert!(all[0].result().is_none() && all[1].result().is_some());
        w.show_loop(0, cx);
        assert!(w.simulation.loops.problems()[0].text.contains("aren't joined"));
        // Undo in this view brings the figure back by itself.
        w.undo(cx);
    });
    cx.run_until_parked();
    view.update(cx, |w, _| {
        let all = w.simulation.loops.found.as_ref().unwrap();
        assert!((all[0].result().unwrap().henries / near - 1.0).abs() < 1e-3);
    });
}

#[gpui::test]
fn a_board_without_a_converter_says_so(cx: &mut TestAppContext) {
    let mut design = converters();
    let parts = std::sync::Arc::make_mut(&mut design.board.footprints);
    parts.retain(|f| f.reference().starts_with('C'));
    let design = Design::new(design.board.clone(), Schematic::default());
    let (view, cx) = open(design, cx);
    view.update(cx, |w, cx| w.simulate(ResultKind::Loops, cx));
    cx.run_until_parked();
    view.update(cx, |w, cx| {
        assert!(w.simulation.loops.found.as_ref().unwrap().is_empty());
        assert!(w.simulation.loops.step.is_none() && painted(w, cx) == [false; 2]);
        w.results_click(None, cx);
        assert_ne!(w.simulation.net, Some(NetId::NONE));
    });
}
