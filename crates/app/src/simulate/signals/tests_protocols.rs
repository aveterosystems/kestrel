//! Protocols that the user sets on nets and net classes, and those of their own.

use ecad_sim::{Carrier, Protocol};
use gpui::{Entity, TestAppContext, VisualTestContext};

use super::tests::{settle, signal};
use crate::{
    example,
    simulate::{Figure, ResultKind},
    workspace::{Workspace, tests::open},
};

/// Types in the two boxes for a new protocol and adds it.
fn add(view: &Entity<Workspace>, cx: &mut VisualTestContext, name: &str, edge: &str) -> usize {
    for (what, words) in [(Figure::NewProtocol, name), (Figure::NewProtocolEdge, edge)] {
        view.update_in(cx, |w, window, cx| {
            // The panel shows them under Whole board.
            w.figure_field(what, "", |_| String::new(), window, cx);
            let input = w.simulation.fields[&what].input.clone();
            input.update(cx, |i, cx| i.set_value(words.to_owned(), window, cx));
        });
    }
    view.update(cx, |w, cx| {
        w.add_typed_protocol(cx);
        w.simulation.setup.signals.protocols.len()
    })
}

#[gpui::test]
fn a_protocol_is_set_on_a_class_and_on_a_net_and_goes_with_its_removal(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |w, cx| w.simulate(ResultKind::Signals, cx));
    settle(cx);
    for (name, edge) in [
        ("", "60"),
        ("usb 3", "60"),
        ("Backplane", ""),
        ("Backplane", "0"),
        ("slow", "60"),
    ] {
        assert_eq!(add(&view, cx, name, edge), 0, "{name} {edge}");
    }
    assert_eq!(add(&view, cx, "Backplane", "60 ps"), 1);
    assert_eq!(add(&view, cx, "backplane", "70"), 1, "taken");
    view.update(cx, |w, cx| {
        let usb = signal(w, "USB.D+");
        let rise = |w: &Workspace| (w.edge_of(usb) * 1e13).round() / 10.;
        assert!(w.speed_of(usb).unwrap().is_guess());
        let class = w.design.board.nets[usb.net.0 as usize].class as usize;
        let class = Carrier::Class(w.design.board.classes[class].name.to_string());
        w.set_protocol(class, Some("Ordinary logic".into()), cx);
        assert_eq!((rise(w), w.speed_of(usb).unwrap().is_guess()), (800., false));
        w.set_protocol(Carrier::Net("USB.D+".into()), Some("Backplane".into()), cx);
        assert_eq!(rise(w), 60.);
        // It is now the fastest on the board, so it is listed first.
        assert_eq!(w.all_signals()[0], usb);
        w.figure_typed(Figure::ProtocolEdge(0), "never", cx);
        assert_eq!(rise(w), 60.);
        w.figure_typed(Figure::ProtocolEdge(0), "70", cx);
        assert_eq!(rise(w), 70.);
        // A figure for the net itself goes before all.
        w.figure_typed(Figure::Edge(usb.net), "90", cx);
        assert_eq!(rise(w), 90.);
        w.figure_typed(Figure::Edge(usb.net), "", cx);
        let own = Protocol {
            name: "Backplane".into(),
            seconds: 70e-12,
        };
        assert_eq!(w.simulation.setup.signals.protocols, [own]);
        w.remove_protocol("Backplane", cx);
        assert_eq!(rise(w), 800., "what its class says");
    });
}
