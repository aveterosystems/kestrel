//! IBIS models put on the pins of a line in the window: the edge they drive, a file that is refused, the resistors
//! tried at the driver, and what is saved. That the waveforms are right is tested in the engine.

use std::{fmt::Write, path::PathBuf};

use gpui::{Entity, TestAppContext, VisualTestContext};

use super::{
    tests::{settle, signal},
    tests_review::filled_example,
};
use crate::{
    simulate::ResultKind,
    workspace::{Selection, Workspace, tests::open},
};

/// A strong driver and a receiver, in a file of their own.
fn file(name: &str) -> PathBuf {
    let mut text = String::from(
        "[IBIS Ver] 3.2\n[File Name] strong.ibs\n[File Rev] 1\n[Component] S\n[Manufacturer] Nobody\n\
         [Package]\nR_pkg 0.1 NA NA\nL_pkg 1n NA NA\nC_pkg 0.3p NA NA\n[Pin] signal_name model_name\n1 OUT out\n\
         2 IN in\n[Model] out\nModel_type Output\nC_comp 1p NA NA\n[Voltage Range] 3.3 NA NA\n[Pulldown]\n",
    );
    for v in [-6.6, 0.0, 6.6] {
        let _ = writeln!(text, "{v} {:e} NA NA", v / 10.0);
    }
    text += "[Pullup]\n";
    for v in [-6.6, 0.0, 6.6] {
        let _ = writeln!(text, "{v} {:e} NA NA", -v / 10.0);
    }
    text += "[Ramp]\ndV/dt_r 1.98/0.3n NA NA\ndV/dt_f 1.98/0.3n NA NA\n";
    if name.starts_with("contradicts") {
        // Two loads that are almost the same, one written to a tenth of a volt.
        for (v_fixture, steps) in [(0.0, 1e6), (0.01, 10.0)] {
            let _ = writeln!(text, "[Rising Waveform]\nR_fixture = 50\nV_fixture = {v_fixture}");
            for n in 0..=40 {
                let v = f64::round(2.75 * f64::from(n) / 40.0 * steps) / steps;
                let _ = writeln!(text, "{:e} {v} NA NA", f64::from(n) * 5e-11);
            }
        }
    }
    text += "[Model] in\nModel_type Input\nVinl = 0.8\nVinh = 2.0\nC_comp 2p NA NA\n[Voltage Range] 3.3 NA NA\n[End]\n";
    let path = std::env::temp_dir().join(format!("{}_{name}", std::process::id()));
    std::fs::write(
        &path,
        if name.starts_with("broken") {
            &text[..300]
        } else {
            &text
        },
    )
    .unwrap();
    path
}

fn with_model(view: &Entity<Workspace>, cx: &mut VisualTestContext, pin: usize, path: PathBuf) {
    view.update(cx, |w, cx| {
        w.simulation.lines.models.asked_for = Some(pin);
        w.use_ibis_file(path, cx);
    });
    settle(cx);
}

#[gpui::test]
fn models_on_the_pins_drive_the_edge_and_are_kept(cx: &mut TestAppContext) {
    let (view, cx) = open(filled_example(), cx);
    view.update(cx, |w, cx| {
        w.selection = Selection::Nothing;
        w.simulate(ResultKind::Signals, cx);
        let line = signal(w, "I2C.SDA");
        w.show_signal(line, cx);
    });
    settle(cx);
    view.update(cx, |w, cx| w.set_driver(0, cx));
    settle(cx);
    let good = file("strong.ibs");
    with_model(&view, cx, 0, good.clone());
    with_model(&view, cx, 1, good.clone());
    view.update(cx, |w, _| {
        let course = w.simulation.lines.running.shown().unwrap();
        let buffers = course.wiring.buffers.as_ref().unwrap();
        assert_eq!(buffers.pins.len(), 2);
        // The pads of the example have other numbers, so each takes the first model that fits.
        let names: Vec<&str> = buffers.pins.iter().map(|b| b.model.name.as_str()).collect();
        assert_eq!(names, ["out", "in"]);
        assert_eq!(course.verdicts.len(), 1);
        assert!(w.driver_has_model());
        // The same models give the same edge, which isn't worked out again.
        assert!(w.wiring().is_some() && w.wiring() == w.wiring());
    });

    // A damaged file is refused and changes nothing.
    let before = view.update(cx, |w, _| w.drive().unwrap());
    with_model(&view, cx, 1, file("broken.ibs"));
    view.update(cx, |w, _| {
        assert_eq!(w.drive().unwrap(), before);
        assert!(w.toast.as_ref().unwrap().text.starts_with("Couldn't read"));
    });

    view.update(cx, |w, cx| w.try_resistors(cx));
    settle(cx);
    let (count, best) = view.update(cx, |w, _| {
        let (tried, best) = w.tried().unwrap();
        (tried.len(), best.map(|at| tried[at].ohms))
    });
    assert_eq!(count, ecad_sim::signals::route::SERIES.len());
    let best = best.unwrap();
    view.update(cx, |w, cx| w.use_resistor(best, cx));
    settle(cx);
    view.update(cx, |w, _| {
        let saved = ecad_sim::Setup::from_json(&w.simulation.setup.to_json()).unwrap();
        let drive = saved.signals.drive("I2C.SDA");
        assert_eq!((drive.models.len(), drive.series), (2, (best > 0.).then_some(best)));
        let course = w.simulation.lines.running.shown().unwrap();
        assert_eq!(course.wiring.buffers.as_ref().unwrap().series, best);
    });
    let _ = std::fs::remove_file(good);
    let _ = std::fs::remove_file(file("broken.ibs"));
}

#[gpui::test]
fn a_model_that_contradicts_itself_is_told_of_and_can_be_taken_off(cx: &mut TestAppContext) {
    let (view, cx) = open(filled_example(), cx);
    view.update(cx, |w, cx| {
        w.selection = Selection::Nothing;
        w.simulate(ResultKind::Signals, cx);
        let line = signal(w, "I2C.SDA");
        w.show_signal(line, cx);
    });
    settle(cx);
    view.update(cx, |w, cx| w.set_driver(0, cx));
    settle(cx);
    let bad = file("contradicts.ibs");
    with_model(&view, cx, 0, bad.clone());
    view.update(cx, |w, _| {
        assert!(w.driver_has_model());
        assert!(w.simulation.lines.running.contradicts.is_some_and(|off| off > 0.02));
    });
    view.update(cx, |w, cx| w.set_pin_model(0, None, cx));
    settle(cx);
    view.update(cx, |w, _| {
        assert_eq!(w.simulation.lines.running.contradicts, None);
        assert!(w.simulation.lines.running.shown().is_some());
    });
    let _ = std::fs::remove_file(bad);
}

/// Puts KiCad's `Sim.*` fields of an IBIS model on the symbol of a part, as KiCad's IBIS demo has them.
fn with_sim_fields(w: &mut Workspace, reference: &str, pad: &str, path: &std::path::Path) {
    let &(at, symbol) = w.design.facts.symbols.get(reference).unwrap().first().unwrap();
    let design = std::sync::Arc::make_mut(&mut w.design);
    let schematic = std::sync::Arc::make_mut(&mut design.schematic);
    let sheet = schematic.instances[at].sheet;
    let sheets = std::sync::Arc::make_mut(&mut schematic.sheets);
    let symbols = &mut std::sync::Arc::make_mut(&mut sheets[sheet]).symbols;
    let symbol = &mut std::sync::Arc::make_mut(symbols)[symbol as usize];
    let fields = [
        ("Sim.Device", "IBIS".to_owned()),
        ("Sim.Type", "DEVICE".into()),
        ("Sim.Library", path.display().to_string()),
        ("Sim.Name", "S".into()),
        ("Sim.Ibis.Pin", "2".into()),
        ("Sim.Ibis.Model", "in".into()),
        ("Sim.Pins", format!("{pad}=2")),
    ];
    let mut property = symbol.properties[0].clone();
    for (name, value) in fields {
        property.name = name.into();
        property.text.text = value.into();
        symbol.properties.push(property.clone());
    }
}

#[gpui::test]
fn a_model_named_in_kicads_sim_fields_is_used(cx: &mut TestAppContext) {
    let (view, cx) = open(filled_example(), cx);
    view.update(cx, |w, cx| {
        w.selection = Selection::Nothing;
        w.simulate(ResultKind::Signals, cx);
        let line = signal(w, "I2C.SDA");
        w.show_signal(line, cx);
    });
    settle(cx);
    view.update(cx, |w, cx| w.set_driver(0, cx));
    settle(cx);
    let good = file("fields.ibs");
    view.update(cx, |w, cx| {
        let pin = w.route().unwrap().pins[1];
        let saved = w.saved_pin(&pin);
        with_sim_fields(w, &saved.part, &saved.pad, &good);
        w.ask_for_edge(cx);
    });
    settle(cx);
    view.update(cx, |w, _| {
        let attached = w.attached();
        assert_eq!(attached.len(), 1);
        let (pin, model, from_kicad) = &attached[0];
        assert_eq!((*pin, model.model.as_str(), *from_kicad), (1, "in", true));
        let course = w.simulation.lines.running.shown().unwrap();
        let buffers = course.wiring.buffers.as_ref().unwrap();
        assert_eq!(buffers.pins.len(), 1);
        assert_eq!(buffers.pins[0].model.name, "in");
        // Nothing is written to the setup: the schematic says it already.
        assert!(w.drive().unwrap().models.is_empty());
    });
    let _ = std::fs::remove_file(good);
}
