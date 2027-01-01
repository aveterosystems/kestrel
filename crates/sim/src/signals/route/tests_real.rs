//! Real routes: against ngspice, whose lossless lines (element T) are solved by code that is not ours, and against
//! `ecad-connect`, which finds in another way what copper joins.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;

use ecad_model::Board;

use super::*;
use crate::Control;
use crate::impedance::Follower;
use crate::signals::Edge;
use crate::signals::waves::{FINE, Network, Part, run_with};

fn demo(file: &str) -> Board {
    let corpus = std::env::var_os("ECAD_CORPUS").map(PathBuf::from);
    let corpus = corpus.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".cache/ecad-corpus"));
    ecad_kicad::load_board(&corpus.join("kicad/demos").join(file))
        .unwrap()
        .board
}

fn route(board: &Board, net: &str) -> Route {
    let stack = Stackup::new(board).unwrap();
    let net = board.net(net).unwrap();
    let mut follower = Follower::new(stack.clone());
    let along = follower.along_net(board, net, None, &Control::default()).unwrap();
    Route::new(board, &stack, net, &along).unwrap()
}

/// The parts of a line in elements that take `least` or longer, as ngspice needs steps shorter than the shortest.
fn elements(parts: &[Part], least: f64) -> Vec<Part> {
    let mut out: Vec<Part> = vec![];
    for part in parts {
        match out.last_mut().filter(|last| last.delay < least || part.delay < least) {
            Some(last) => {
                let inductance = last.delay * last.ohms + part.delay * part.ohms;
                let capacitance = last.delay / last.ohms + part.delay / part.ohms;
                last.delay = (inductance * capacitance).sqrt();
                last.ohms = (inductance / capacitance).sqrt();
                last.resistance += part.resistance;
            }
            None => out.push(*part),
        }
    }
    out
}

/// Every line as elements in a row, and the driver as a table of its edge.
fn deck(network: &Network, places: &[usize], until: f64) -> String {
    let edge = network.driver.edge;
    let start = 1.57 * edge.long_rise();
    let mut out = String::from("an edge down a route\n");
    let table: Vec<String> = (0..=1000)
        .map(|i| 2.0 * start * f64::from(i) / 1000.0)
        .map(|t| format!("{t:e} {:.9}", edge.height(t - start)))
        .collect();
    writeln!(out, "Vd d 0 PWL({})", table.join("\n+ ")).unwrap();
    writeln!(out, "Rd d p{} {}", network.driver.place, network.driver.ohms).unwrap();
    let mut shortest = f64::INFINITY;
    for (i, line) in network.lines.iter().enumerate() {
        let parts = elements(&line.parts, 2e-13);
        let node = |k: usize| match k {
            0 => format!("p{}", line.ends[0]),
            k if k == parts.len() => format!("p{}", line.ends[1]),
            k => format!("l{i}_{k}"),
        };
        for (k, part) in parts.iter().enumerate() {
            shortest = shortest.min(part.delay);
            let (from, to) = (node(k), node(k + 1));
            if part.resistance > 0.0 {
                // ngspice's own lossy line, solved by convolution: R, L and C over a length of one.
                let (l, c) = (part.delay * part.ohms, part.delay / part.ohms);
                writeln!(out, "O{i}_{k} {from} 0 {to} 0 lossy{i}_{k}").unwrap();
                writeln!(
                    out,
                    ".model lossy{i}_{k} ltra r={:e} l={l:e} g=0 c={c:e} len=1",
                    part.resistance
                )
                .unwrap();
            } else {
                writeln!(out, "T{i}_{k} {from} 0 {to} 0 Z0={} TD={:e}", part.ohms, part.delay).unwrap();
            }
        }
    }
    for (i, load) in network.loads.iter().enumerate() {
        if let Some(ohms) = load.ohms {
            writeln!(out, "Rl{i} p{} 0 {ohms}", load.place).unwrap();
        }
        if load.farads > 0.0 {
            writeln!(out, "Cl{i} p{} 0 {:e}", load.place, load.farads).unwrap();
        }
    }
    println!("{} lines, shortest part {:.3} ps", network.lines.len(), shortest * 1e12);
    let step = (edge.long_rise() / 400.0).min(shortest * 0.9);
    let asked: Vec<String> = places.iter().map(|p| format!("v(p{p})")).collect();
    writeln!(
        out,
        ".options reltol=1e-5 abstol=1e-9 vntol=1e-7\n.tran {step:e} {until:e} 0 {step:e}\n.print tran {}\n.end",
        asked.join(" ")
    )
    .unwrap();
    out
}

/// The voltages that ngspice prints, each with its moment.
fn spice(deck: &str, count: usize) -> Vec<(f64, Vec<f64>)> {
    let file = std::env::temp_dir().join(format!("route_{}.cir", std::process::id()));
    std::fs::write(&file, deck).unwrap();
    let run = Command::new("ngspice")
        .arg("-b")
        .arg(&file)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    std::fs::remove_file(&file).unwrap();
    let mut out: Vec<(f64, Vec<f64>)> = vec![];
    // Long tables come in pages, and wide ones a few columns at a time.
    for row in String::from_utf8_lossy(&run.stdout).lines() {
        let cells: Vec<f64> = row.split_whitespace().map_while(|c| c.parse().ok()).collect();
        let [index, seconds, volts @ ..] = &cells[..] else {
            continue;
        };
        let index = *index as usize;
        if index == out.len() {
            out.push((*seconds, volts.to_vec()));
        } else if let Some(known) = out.get_mut(index).filter(|known| known.1.len() < count) {
            known.1.extend(volts);
        }
    }
    assert!(out.len() > 100, "{}", String::from_utf8_lossy(&run.stderr));
    out
}

/// The largest difference at any pin that copper joins to the first.
fn compare(name: &str, route: &Route, wiring: &Wiring) -> f64 {
    let played = route.play(wiring, &AtomicBool::new(false)).unwrap();
    let reached = route.reached(route.pins[wiring.driver].place);
    let (network, _) = route.network(wiring, &reached);
    let places: Vec<usize> = played.joined.iter().map(|&p| route.pins[p].place).collect();
    let until = (played.seconds(played.moments() as f64) - played.seconds(0.0)).min(20.0 * wiring.edge.long_rise());
    let theirs = spice(&deck(&network, &places, until), places.len());
    let mut most: f64 = 0.0;
    for (at, &pin) in played.joined.iter().enumerate() {
        let (trace, _) = played.at_pin(pin).unwrap();
        for (i, volts) in trace.iter().enumerate() {
            let seconds = played.seconds(i as f64) - played.seconds(0.0);
            let after = theirs.partition_point(|t| t.0 < seconds);
            let (Some(b), Some(a)) = (theirs.get(after), theirs.get(after.saturating_sub(1))) else {
                continue;
            };
            let share = if b.0 > a.0 { (seconds - a.0) / (b.0 - a.0) } else { 0.0 };
            let wanted = a.1[at] + (b.1[at] - a.1[at]) * share;
            most = most.max((f64::from(*volts) * played.level() - wanted).abs());
        }
    }
    let reading = played.at_pin(*played.joined.last().unwrap()).unwrap().1;
    println!(
        "{name}: {} pins, {:.4} % of the step apart, {reading:?}",
        places.len(),
        most * 100.0
    );
    most
}

#[test]
#[ignore = "needs the demo boards and ngspice"]
fn real_routes_ring_as_in_ngspice() {
    let board = demo("tiny_tapeout/tinytapeout-demo.kicad_pcb");
    // ngspice needs minutes for the larger two, so the loads are only on the first.
    let held = vec![(4, Some(60.0), 0.0), (1, None, 5e-12)];
    for (net, loads) in [("out0", vec![]), ("out0", held), ("out4", vec![]), ("in3", vec![])] {
        let wiring = Wiring {
            driver: 0,
            ohms: 25.0,
            edge: Edge::from_10_to_90(300e-12),
            loads,
            buffers: None,
        };
        let most = compare(net, &route(&board, net), &wiring);
        assert!(most < 1e-3, "{net}: {most}");
    }
}

#[test]
#[ignore = "needs the demo boards"]
fn half_the_step_gives_the_same_edge() {
    let board = demo("tiny_tapeout/tinytapeout-demo.kicad_pcb");
    for net in ["out0", "out4", "in3"] {
        let route = route(&board, net);
        let edge = Edge::from_10_to_90(300e-12);
        let wiring = Wiring {
            driver: 0,
            ohms: 25.0,
            edge,
            loads: vec![(1, None, 5e-12)],
            buffers: None,
        };
        let (network, _) = route.network(&wiring, &route.reached(route.pins[0].place));
        let places: Vec<usize> = route.pins.iter().map(|pin| pin.place).collect();
        let step = edge.long_rise() / FINE;
        let run = |step| run_with(&network, &places, step, &AtomicBool::new(false)).unwrap();
        let (whole, half) = (run(step), run(step / 2.0));
        let mut most: f64 = 0.0;
        for (ours, finer) in whole.traces.iter().zip(&half.traces) {
            for (i, volts) in ours.iter().enumerate() {
                // Long runs keep fewer pictures, so not every moment is in both.
                let at = i as f64 * whole.every / half.every;
                let same = (at.fract() < 1e-6).then(|| finer.get(at as usize)).flatten();
                let Some(other) = same else { continue };
                most = most.max(f64::from((volts - other).abs()) * whole.level);
            }
        }
        println!("{net}: {:.4} % of the step apart", most * 100.0);
        assert!(most < 2e-3, "{net}: {most}");
    }
}

#[test]
#[ignore = "needs the demo boards"]
fn copper_joins_the_pins_that_the_ratsnest_says() {
    for file in [
        "tiny_tapeout/tinytapeout-demo.kicad_pcb",
        "complex_hierarchy/complex_hierarchy.kicad_pcb",
    ] {
        let board = demo(file);
        let connected = ecad_connect::Connectivity::new(&board);
        let mut count = 0;
        let mut follower = Follower::new(Stackup::new(&board).unwrap());
        for net in (1..board.nets.len()).map(|n| NetId(n as u32)) {
            let stack = Stackup::new(&board).unwrap();
            let Ok(along) = follower.along_net(&board, net, None, &Control::default()) else {
                continue;
            };
            let Ok(route) = Route::new(&board, &stack, net, &along) else {
                continue;
            };
            let pad = |pin: &Pin| ecad_connect::ItemId::Pad {
                footprint: pin.part,
                pad: pin.pad,
            };
            for (from, pin) in route.pins.iter().enumerate() {
                let theirs = connected.cluster_of(pad(pin));
                let same = route.pins.iter().map(|other| theirs.contains(&pad(other)));
                assert!(
                    same.eq(route.joined_to(from)),
                    "{file}: {}",
                    board.nets[net.0 as usize].name
                );
            }
            count += 1;
        }
        assert!(count > 10, "{file}: {count}");
    }
}
