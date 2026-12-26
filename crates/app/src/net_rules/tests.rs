//! What nets ask for, set in their properties with clicks and keys, on a project of three nets with two parts.

use ecad_model::{NetId, PadJoin, Topology};
use ecad_rules::NetRules;
use gpui::{Entity, TestAppContext, VisualTestContext, px, size};

use super::figures::NetFigure::{self, *};
use crate::{
    design::open::open_design,
    net_classes::tests::{GND, Project, VCC, press, run, said, select},
    workspace::{Selection, Workspace, tests::ALL},
};

/// VCC and GND each go from one part to the other, and neither is routed.
const BOARD: &str = r#"(kicad_pcb (version 20241229) (generator "pcbnew") (generator_version "9.0")
    (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
    (net 0 "") (net 1 "VCC") (net 2 "GND") (net 3 "/DDR0")
    (gr_rect (start 0 0) (end 40 30) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts") (uuid "e"))
    (footprint "a:b" (layer "F.Cu") (uuid "f1") (at 10 10) (property "Reference" "R1" (at 0 0) (layer "F.SilkS"))
        (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net 1 "VCC"))
        (pad "2" smd rect (at 0 5) (size 1 1) (layers "F.Cu") (net 2 "GND")))
    (footprint "a:b" (layer "F.Cu") (uuid "f2") (at 30 10) (property "Reference" "R2" (at 0 0) (layer "F.SilkS"))
        (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net 1 "VCC"))
        (pad "2" smd rect (at 0 5) (size 1 1) (layers "F.Cu") (net 2 "GND")))
    (segment (start 5 25) (end 30 25) (width 0.3) (layer "F.Cu") (net 1) (uuid "a"))
    (segment (start 5 28) (end 30 28) (width 0.3) (layer "F.Cu") (net 2) (uuid "b")))"#;

/// The window with one net selected and all of its sections open.
fn window<'a>(project: &Project, cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let (view, cx) = project.window(cx);
    // High enough for all of them at once.
    cx.simulate_resize(size(px(1480.), px(2600.)));
    // Only an active window tells its boxes that they are left.
    cx.update(|window, _| window.activate_window());
    view.update(cx, |this, cx| {
        for name in ["Length and vias", "Copper areas", "Routing options"] {
            this.fold_section(name, cx);
        }
    });
    select(&view, cx, Selection::Net(VCC));
    (view, cx)
}

fn own(view: &Entity<Workspace>, cx: &mut VisualTestContext, net: NetId) -> NetRules {
    view.update(cx, |this, _| {
        this.ready_net_rules().map(|ready| ready.rules.net_rules(net)).unwrap()
    })
}

/// Types in a box as a user does, and enters it.
fn enter(cx: &mut VisualTestContext, name: &'static str, words: &str) {
    press(cx, name);
    cx.simulate_keystrokes(&format!("{ALL} backspace"));
    cx.simulate_input(words);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

/// What is in a box, and what it says in grey when that is nothing.
fn read(view: &Entity<Workspace>, cx: &mut VisualTestContext, figure: NetFigure) -> (String, String) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    view.read_with(cx, |this, cx| {
        let boxes = &this.net_rules.boxes;
        let words = boxes.state(&figure).read(cx).value().to_string();
        (words, boxes.placeholder(&figure).to_owned())
    })
}

fn depth(view: &Entity<Workspace>, cx: &VisualTestContext) -> usize {
    view.read_with(cx, |this, _| this.editing.history().depth())
}

/// A line of the menu that is open.
fn choose(cx: &mut VisualTestContext, name: &'static str, line: &'static str) {
    press(cx, name);
    press(cx, line);
}

fn mm(length: f64) -> Option<i64> {
    Some((length * 1e6).round() as i64)
}

#[gpui::test]
fn a_width_is_set_undone_done_again_and_cleared(cx: &mut TestAppContext) {
    let project = Project::of(BOARD);
    let (view, cx) = window(&project, cx);
    assert_eq!(
        read(&view, cx, TrackUsual),
        (String::new(), "0.250".into()),
        "the class decides"
    );
    assert!(cx.debug_bounds("clear Track").is_none());

    enter(cx, "net TrackUsual", "0.4");
    assert_eq!(own(&view, cx, VCC).track_width.usual, mm(0.4));
    assert_eq!((read(&view, cx, TrackUsual).0, depth(&view, cx)), ("0.400".into(), 1));
    // The keyboard is still in the box, which has to follow all the same.
    run(&view, cx, "undo");
    assert_eq!(own(&view, cx, VCC), NetRules::default());
    assert_eq!(read(&view, cx, TrackUsual), (String::new(), "0.250".into()));
    run(&view, cx, "redo");
    assert_eq!(read(&view, cx, TrackUsual).0, "0.400");

    press(cx, "clear Track");
    // A minimum above what the class has as usual is what new tracks get.
    enter(cx, "net TrackMin", "0.35");
    assert_eq!(read(&view, cx, TrackUsual), (String::new(), "0.350".into()));
    press(cx, "clear Track");
    assert_eq!(own(&view, cx, VCC), NetRules::default());
    assert_eq!(read(&view, cx, TrackUsual), (String::new(), "0.250".into()));
}

#[gpui::test]
fn what_cannot_be_is_said_and_changes_nothing(cx: &mut TestAppContext) {
    let project = Project::of(BOARD);
    let (view, cx) = window(&project, cx);
    let wrong = |cx: &VisualTestContext, figure| {
        view.read_with(cx, |this, _| this.net_rules.boxes.wrong(&figure).map(str::to_owned))
    };
    enter(cx, "net TrackMin", "0.05");
    let below = "Track width 0.05 mm is below the board's 0.2 mm. Raise it, or lower the limit in the board setup.";
    assert_eq!(wrong(cx, TrackMin).as_deref(), Some(below));
    // Leaving the box puts back what was there.
    press(cx, "net Clearance");
    assert_eq!(read(&view, cx, TrackMin), (String::new(), "0.200".into()));
    press(cx, "net TrackMin");
    cx.simulate_input("0.05");
    press(cx, "net Clearance");
    let told = said(&view, cx);
    assert!(told.ends_with("Minimum track width wasn't changed."), "{told:?}");
    enter(cx, "net MostVias", "2.5");
    assert_eq!(wrong(cx, MostVias).as_deref(), Some("Not a whole number."));
    enter(cx, "net NeckLength", "2");
    assert_eq!(
        wrong(cx, NeckLength).as_deref(),
        Some("Enter the neck-down width first.")
    );
    enter(cx, "net Priority", "101");
    assert_eq!(
        wrong(cx, Priority).as_deref(),
        Some("Routing priority must be 0 to 100.")
    );
    assert_eq!((own(&view, cx, VCC), depth(&view, cx)), (NetRules::default(), 0));
}

#[gpui::test]
fn several_nets_change_in_one_step_and_say_where_they_differ(cx: &mut TestAppContext) {
    let project = Project::of(BOARD);
    let (view, cx) = window(&project, cx);
    enter(cx, "net Clearance", "0.3");
    select(&view, cx, Selection::Tracks(vec![0, 1]));
    assert_eq!(read(&view, cx, Clearance), (String::new(), "Mixed".into()));
    // VCC is in the default class and GND in Power.
    assert_eq!(read(&view, cx, TrackUsual), (String::new(), "Mixed".into()));
    assert_eq!(read(&view, cx, Via), (String::new(), "0.600".into()));

    enter(cx, "net Via", "0.8");
    let vias = |cx: &mut VisualTestContext| [VCC, GND].map(|net| own(&view, cx, net).via_diameter.usual);
    assert_eq!((vias(cx), depth(&view, cx)), ([mm(0.8); 2], 2));
    run(&view, cx, "undo");
    assert_eq!(vias(cx), [None; 2]);

    press(cx, "clear Clearance");
    assert_eq!(own(&view, cx, VCC), NetRules::default());
    assert_eq!(read(&view, cx, Clearance), (String::new(), "0.200".into()));
}

#[gpui::test]
fn a_layer_goes_off_and_on_but_never_the_last(cx: &mut TestAppContext) {
    let project = Project::of(BOARD);
    let (view, cx) = window(&project, cx);
    let off = |cx: &mut VisualTestContext| own(&view, cx, VCC).layers_off.iter().count();
    press(cx, "layer B");
    assert_eq!(off(cx), 1);
    press(cx, "layer F");
    assert_eq!(
        (off(cx), said(&view, cx)),
        (1, "No layer is left for tracks. Leave one on.".into())
    );
    press(cx, "layer B");
    assert_eq!(off(cx), 0);
    press(cx, "layer F");
    press(cx, "clear Layers");
    assert_eq!(off(cx), 0);
}

#[gpui::test]
fn what_is_chosen_from_lists_and_switches_is_kept(cx: &mut TestAppContext) {
    let project = Project::of(BOARD);
    let (view, cx) = window(&project, cx);
    choose(cx, "net Pads", "line Solid");
    press(cx, "Remove loops");
    choose(cx, "net Topology", "line Star");
    let start = |cx: &mut VisualTestContext| match own(&view, cx, VCC).routing.topology {
        Topology::Star(pad) => pad.footprint.to_string(),
        _ => String::new(),
    };
    assert_eq!(start(cx), "f1");
    choose(cx, "net Start pad", "line R2 pad 1");
    assert_eq!(start(cx), "f2");
    enter(cx, "net NeckWidth", "0.22");
    enter(cx, "net NeckLength", "2");
    let now = own(&view, cx, VCC);
    assert_eq!((now.join, now.routing.keeps_loops), (Some(PadJoin::Solid), true));
    let neck = now.routing.neck.map(|neck| (Some(neck.width), Some(neck.longest)));
    assert_eq!(neck, Some((mm(0.22), mm(2.0))));

    for clear in ["clear Pads", "clear Topology", "clear Neck-down"] {
        press(cx, clear);
    }
    press(cx, "Remove loops");
    assert_eq!(own(&view, cx, VCC), NetRules::default());
}

/// The lines are only left out of the drawing. What is still to route stays known.
#[gpui::test]
fn the_ratsnest_of_a_net_is_hidden_and_shown(cx: &mut TestAppContext) {
    let project = Project::of(BOARD);
    let (view, cx) = window(&project, cx);
    // How many lines are drawn of each net and how many are to route, and which picture of the board it is.
    let now = |cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            let known = this.connections.as_ref().unwrap();
            let drawn = |net| known.drawn().filter(|line| line.net == net).count();
            assert_eq!(known.ratsnest.is_empty(), known.drawn().count() == 0);
            ([drawn(VCC), drawn(GND)], known.missing, this.editing.version)
        })
    };
    let (before, missing, version) = now(cx);
    assert!(before.iter().all(|count| *count > 0));
    press(cx, "Hide");
    // Nothing is checked or filled again for it, so it is still the same picture.
    assert_eq!(now(cx), ([0, before[1]], missing, version));
    run(&view, cx, "undo");
    assert_eq!(now(cx).0, before);
    run(&view, cx, "redo");
    run(&view, cx, "save");
    let again = open_design(&project.path()).unwrap();
    assert!(again.board.routing_of(VCC).unwrap().hides_ratsnest);

    // One of two is hidden, so neither is marked, and both go together from here.
    select(&view, cx, Selection::Tracks(vec![0, 1]));
    press(cx, "Hide");
    assert_eq!(now(cx).0, [0, 0]);
    press(cx, "Show");
    assert_eq!(now(cx).0, before);
    assert_eq!(own(&view, cx, VCC), NetRules::default());
}

#[gpui::test]
fn all_is_there_after_saving_and_opening_again(cx: &mut TestAppContext) {
    let project = Project::of(BOARD);
    let (view, cx) = window(&project, cx);
    enter(cx, "net LengthMax", "42");
    enter(cx, "net SpokeWidth", "0.6");
    enter(cx, "net Priority", "80");
    let set = own(&view, cx, VCC);
    run(&view, cx, "save");
    let rules = project.file("t.kicad_dru");
    assert!(rules.contains("(constraint length (max 42mm))"), "{rules}");

    let again = open_design(&project.path()).unwrap();
    view.update(cx, |this, cx| this.set_design(again, None, cx));
    cx.run_until_parked();
    select(&view, cx, Selection::Net(VCC));
    assert_eq!(own(&view, cx, VCC), set);
    assert_eq!(read(&view, cx, LengthMax).0, "42.000");
}

#[gpui::test]
fn a_rule_that_decides_all_the_same_is_named(cx: &mut TestAppContext) {
    let project = Project::of(BOARD);
    let rule = "(version 1)\n(rule house (constraint track_width (min 0.5mm)))\n\
        (rule \"GND, B\" (layer \"B.Cu\") (condition \"A.NetClass == 'Power'\") (constraint disallow track))\n";
    let (view, cx) = window(&project, cx);
    view.update(cx, |this, cx| {
        let change = ecad_rules::NetChange {
            custom_rules: Some(rule.into()),
            ..Default::default()
        };
        this.take_in(change, cx)
    });
    cx.run_until_parked();
    assert_eq!(read(&view, cx, TrackMin), (String::new(), "0.500".into()));
    assert!(cx.debug_bounds("origin TrackMin").is_some());
    enter(cx, "net TrackUsual", "0.4");
    let below = view.read_with(cx, |this, _| this.net_rules.boxes.wrong(&TrackUsual).map(str::to_owned));
    let why = "Track width 0.4 mm is below the minimum of rule house, 0.5 mm. Set a minimum too.";
    assert_eq!(below.as_deref(), Some(why));

    select(&view, cx, Selection::Net(GND));
    press(cx, "layer B");
    assert_eq!(said(&view, cx), "Rule GND, B keeps tracks off B.");
}

#[gpui::test]
fn rules_of_nets_that_are_gone_are_listed_and_removed(cx: &mut TestAppContext) {
    let project = Project::of(BOARD);
    let (view, cx) = window(&project, cx);
    view.update(cx, |this, cx| {
        let rule = "(version 1)\n(rule OLD (condition \"A.NetName == 'OLD'\") (constraint via_count (max 2)))\n";
        let change = ecad_rules::NetChange {
            custom_rules: Some(rule.into()),
            ..Default::default()
        };
        this.take_in(change, cx)
    });
    select(&view, cx, Selection::Nothing);
    press(cx, "Remove rules of OLD");
    let text = |cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            this.design.board.custom_rules.as_deref().map(str::to_owned)
        })
    };
    assert_eq!(text(cx).as_deref(), Some("(version 1)\n"));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(cx.debug_bounds("Rules of missing nets").is_none());
}

#[gpui::test]
fn a_higher_priority_is_higher_among_the_nets_to_route(cx: &mut TestAppContext) {
    let project = Project::of(BOARD);
    let (view, cx) = window(&project, cx);
    let to_route = |cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            let group = &this.browser.groups[1][0];
            let entries = group
                .entries
                .iter()
                .map(|entry| format!("{} {}", entry.name, entry.about));
            entries.collect::<Vec<_>>()
        })
    };
    assert_eq!(to_route(cx), ["GND ", "VCC "]);
    enter(cx, "net Priority", "5");
    assert_eq!(to_route(cx), ["VCC priority 5", "GND "]);
}
