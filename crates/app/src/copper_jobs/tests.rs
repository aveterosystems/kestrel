//! Matching the lengths of nets and adding areas for supplies in their popovers, with clicks and keys.

use ecad_edit::Item;
use ecad_model::{LayerId, NetId};
use gpui::{TestAppContext, VisualTestContext};

use crate::{
    editing::boxes::Figure,
    net_classes::tests::{BOARD, DDR, GND, Project, press, run, said},
    workspace::{Selection, tests::ALL},
};

#[gpui::test]
fn nets_are_made_as_long_as_the_longest_or_as_typed(cx: &mut TestAppContext) {
    // GND is 25 mm long, and the memory line 21 mm.
    let project = Project::of(&BOARD.replacen("(end 30 25)", "(end 26 25)", 1));
    let (view, cx) = project.window(cx);
    let length = |cx: &VisualTestContext, net: NetId| view.read_with(cx, |this, _| this.net_length(net)).unwrap();
    assert_eq!((length(cx, GND), length(cx, DDR)), (25e6, 21e6));
    run(&view, cx, "matchlengths");
    assert!(cx.debug_bounds("matchnow").is_none(), "nothing is selected");
    cx.simulate_keystrokes("escape");
    let both = Selection::of([Item::Track(1), Item::Track(2)]);
    view.update(cx, |this, cx| this.select(both.clone(), false, cx));
    run(&view, cx, "matchlengths");
    press(cx, "matchnow");
    assert!(
        (length(cx, DDR) - 25e6).abs() <= 0.1e6,
        "{} {}",
        length(cx, DDR),
        said(&view, cx)
    );
    assert_eq!(length(cx, GND), 25e6);
    let nets = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.nets_selected());
    assert_eq!(nets(cx), [GND, DDR], "the same nets stay selected");
    run(&view, cx, "undo");
    assert_eq!(length(cx, DDR), 21e6, "one step");

    // A length and a tolerance of their own.
    view.update(cx, |this, cx| this.select(both, false, cx));
    run(&view, cx, "matchlengths");
    for (figure, words) in [(Figure::MatchLength, "30"), (Figure::MatchWithin, "0.02")] {
        view.update_in(cx, |this, window, cx| this.focus_figure(figure, window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes(ALL);
        cx.simulate_input(words);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
    }
    press(cx, "matchnow");
    for net in [GND, DDR] {
        assert!(
            (length(cx, net) - 30e6).abs() <= 0.02e6,
            "{} {}",
            length(cx, net),
            said(&view, cx)
        );
    }
}

/// J1 feeds U1 with 5 V, which has a capacitor. Both have a signal too.
fn fed() -> Project {
    let part = |reference: &str, x: f64, pads: &[(f64, &str, &str)]| {
        let pad = |(n, (y, net, kind)): (usize, &(f64, &str, &str))| {
            format!(
                "(pad \"{}\" smd rect (at 0 {y}) (size 1 1) (layers \"F.Cu\" \"F.Mask\") (net \"{net}\") (pintype \"{kind}\"))",
                n + 1
            )
        };
        let pads: String = pads.iter().enumerate().map(pad).collect();
        format!(
            "(footprint \"{reference}\" (layer \"F.Cu\") (uuid \"{reference}\") (at {x} 15) \
             (property \"Reference\" \"{reference}\" (at 0 0) (layer \"F.SilkS\")) {pads})"
        )
    };
    let parts = [
        part(
            "J1",
            6.,
            &[(-3., "+5V", "passive"), (0., "GND", "passive"), (3., "SDA", "passive")],
        ),
        part("C1", 24., &[(-3., "+5V", "passive"), (0., "GND", "passive")]),
        part(
            "U1",
            30.,
            &[
                (-3., "+5V", "power_in"),
                (0., "GND", "power_in"),
                (3., "SDA", "bidirectional"),
            ],
        ),
    ];
    Project::of(&format!(
        r#"(kicad_pcb (version 20260206) (generator "pcbnew") (generator_version "10.0")
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 40 30) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts") (uuid "e"))
        {})"#,
        parts.concat()
    ))
}

/// How many areas there are on the top and on the bottom, and how many tracks.
fn copper(view: &gpui::Entity<crate::workspace::Workspace>, cx: &VisualTestContext) -> (usize, usize, usize) {
    view.read_with(cx, |this, _| {
        let board = &this.design.board;
        let on = |layer: u8| {
            let areas = board.zones.iter().filter(|zone| zone.layers.contains(LayerId(layer)));
            areas.count()
        };
        (on(0), on(31), board.tracks.len())
    })
}

#[gpui::test]
fn supplies_get_areas_on_the_layer_and_with_the_clearance_that_are_chosen(cx: &mut TestAppContext) {
    let project = fed();
    let (view, cx) = project.window(cx);
    run(&view, cx, "supplyareas");
    press(cx, "addsupplyareas");
    assert_eq!(said(&view, cx), "Added areas of +5V on F.Cu.");
    assert_eq!(copper(&view, cx), (1, 0, 0));
    view.read_with(cx, |this, _| {
        assert_eq!(&*this.command_title("undo"), "Undo add supply areas");
    });
    run(&view, cx, "undo");
    assert_eq!(copper(&view, cx), (0, 0, 0), "one step");

    run(&view, cx, "supplyareas");
    press(cx, "supplylayer");
    cx.simulate_keystrokes("down down down enter");
    view.update(cx, |this, _| {
        assert_eq!(this.copper_jobs.supplies.layer, this.design.board.copper().last());
        assert!(this.set_copper_choice(Figure::SupplyClearance, "9").is_err());
        this.set_copper_choice(Figure::SupplyClearance, "0.35").unwrap();
    });
    press(cx, "addsupplyareas");
    view.read_with(cx, |this, _| {
        let zone = &this.design.board.zones[0];
        assert_eq!(
            (zone.clearance, zone.layers.iter().next()),
            (350_000, this.design.board.copper().last())
        );
    });
}

#[gpui::test]
fn routing_everything_adds_areas_for_supplies_first_if_that_is_on(cx: &mut TestAppContext) {
    let project = fed();
    let (view, cx) = project.window(cx);
    run(&view, cx, "auto");
    press(cx, "autoroutenow");
    let (areas, _, tracks) = copper(&view, cx);
    assert!(areas == 0 && tracks > 0, "no layer is for power: {}", said(&view, cx));
    run(&view, cx, "undo");
    run(&view, cx, "auto");
    press(cx, "autosupplies");
    press(cx, "autoroutenow");
    let (areas, _, tracks) = copper(&view, cx);
    assert!(areas == 1 && tracks > 0, "{}", said(&view, cx));
    run(&view, cx, "undo");
    assert_eq!(copper(&view, cx), (0, 0, 0), "one step");
}
