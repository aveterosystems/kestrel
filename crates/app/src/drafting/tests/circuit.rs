//! A whole design from an empty project, by clicks and keys: a regulator with its capacitors, and a light on a sheet
//! of its own. KiCad has to find the same nets in it, and the same faults.

use std::{collections::BTreeMap, sync::Arc, time::Duration};

use ecad_kicad::{KicadFolders, load_symbol};

use super::{
    kicad::{Netlist, faults_by_kicad, nets_by_kicad},
    *,
};
use crate::checks::{Set, finding::Kind};

/// Picks a part from KiCad's library, as the part browser does.
fn pick(view: &Entity<Workspace>, cx: &mut VisualTestContext, id: &str) {
    let folders = KicadFolders::installed().expect("KiCad is installed");
    let top = view.read_with(cx, |this, _| this.file.clone().unwrap());
    let def = Arc::new(load_symbol(&top, &folders, id).unwrap());
    view.update_in(cx, |this, window, cx| this.place_symbol(def, window, cx));
    cx.run_until_parked();
}

/// Places a power symbol: the one so many lines below the first in the menu.
fn power(view: &Entity<Workspace>, cx: &mut VisualTestContext, line: usize, places: &[(f64, f64)]) {
    hover(view, cx, places[0]);
    press(cx, "p o");
    for _ in 0..line {
        press(cx, "down");
    }
    press(cx, "enter");
    places.iter().for_each(|at| click(view, cx, *at));
    press(cx, "escape");
}

fn wire(view: &Entity<Workspace>, cx: &mut VisualTestContext, from: (f64, f64), to: (f64, f64)) {
    press(cx, "p w");
    click(view, cx, from);
    click(view, cx, to);
    press(cx, "escape");
}

fn draw_the_supply(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    pick(view, cx, "Regulator_Linear:AMS1117-3.3");
    click(view, cx, (101.6, 76.2));
    press(cx, "escape");
    pick(view, cx, "Device:C");
    click(view, cx, (81.28, 80.01));
    click(view, cx, (121.92, 80.01));
    press(cx, "escape");
    wire(view, cx, (81.28, 76.2), (93.98, 76.2));
    wire(view, cx, (109.22, 76.2), (121.92, 76.2));
    // GND is the first in the menu, and then the first of those the design uses.
    power(view, cx, 0, &[(81.28, 83.82), (101.6, 83.82), (121.92, 83.82)]);
    // Below it are the line, +3V3 and +5V.
    power(view, cx, 2, &[(81.28, 76.2)]);
    press(cx, "p n");
    click(view, cx, (115.57, 76.2));
    enter(cx, "3V3");
    press(cx, "escape escape");
}

fn draw_the_light(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    press(cx, "p s");
    click(view, cx, (139.7, 66.04));
    click(view, cx, (165.1, 86.36));
    enter(cx, "Light");
    click(view, cx, (139.7, 76.2));
    enter(cx, "VCC");
    press(cx, "escape");
    wire(view, cx, (121.92, 76.2), (139.7, 76.2));
    double_click(view, cx, (152.4, 81.));
    settle(view, cx);
    pick(view, cx, "Device:R");
    click(view, cx, (101.6, 67.31));
    press(cx, "escape");
    pick(view, cx, "Device:LED");
    // Its cathode points down.
    press(cx, "space");
    click(view, cx, (101.6, 74.93));
    press(cx, "escape");
    power(view, cx, 0, &[(101.6, 78.74)]);
    hover(view, cx, (101.6, 63.5));
    run(view, cx, "port");
    click(view, cx, (101.6, 63.5));
    enter(cx, "VCC");
    press(cx, "escape escape");
}

fn our_faults(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> BTreeMap<String, usize> {
    run(view, cx, "erc");
    let has_run =
        |cx: &mut VisualTestContext| view.read_with(cx, |this, _| !this.checks.of(Set::Schematic).is_running());
    for _ in 0..600 {
        if has_run(cx) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
        cx.run_until_parked();
    }
    view.read_with(cx, |this, _| {
        let findings = this
            .checks
            .of(Set::Schematic)
            .findings
            .clone()
            .expect("the checks have run");
        let mut all = BTreeMap::new();
        for finding in &findings.all {
            let Kind::Schematic(kind) = finding.kind else { continue };
            *all.entry(kind.key().to_owned()).or_default() += 1;
        }
        all
    })
}

#[gpui::test]
#[ignore = "needs KiCad with its libraries"]
fn a_circuit_from_nothing_is_what_kicad_reads(cx: &mut TestAppContext) {
    let project = Project::empty();
    let file = ecad_kicad::new_project(&project.0.join("supply")).unwrap();
    let top = file.with_extension("kicad_sch");
    assert!(faults_by_kicad(&top).is_empty(), "an empty project has no faults");
    let (view, cx) = window_on(&project, file, cx);
    draw_the_supply(&view, cx);
    draw_the_light(&view, cx);
    run(&view, cx, "save");
    view.read_with(cx, |this, _| assert!(!this.has_changes()));

    let expected = [
        ("+5V", "C1.1 U1.3"),
        ("/3V3", "C2.1 R1.1 U1.2"),
        ("GND", "C1.2 C2.2 D1.1 U1.1"),
        ("Net-(D1-A)", "D1.2 R1.2"),
    ];
    let pins = |pins: &str| pins.split(' ').map(str::to_owned).collect();
    let expected: Netlist = expected
        .into_iter()
        .map(|(net, joined)| (net.into(), pins(joined)))
        .collect();
    assert_eq!(nets_by_kicad(&top), expected);
    let theirs = faults_by_kicad(&top);
    println!("KiCad finds {theirs:?}");
    assert_eq!(our_faults(&view, cx), theirs);
}

#[gpui::test]
fn a_new_project_is_made_and_opened(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 66.04));
    press(cx, "right");
    run(&view, cx, "new");
    cx.simulate_prompt_answer("Don't save");
    cx.run_until_parked();
    cx.simulate_new_path_selection(|_| Some(project.0.join("Fresh")));
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert_eq!((&*this.design.name, this.view), ("Fresh", View::Schematic));
        assert_eq!((this.design.schematic.instances.len(), this.has_changes()), (1, false));
    });
    // It is there already, and is left alone.
    run(&view, cx, "new");
    cx.simulate_new_path_selection(|_| Some(project.0.join("Fresh")));
    cx.run_until_parked();
    let said = said(&view, cx);
    assert!(said.starts_with("The project could not be made."), "{said}");
}
