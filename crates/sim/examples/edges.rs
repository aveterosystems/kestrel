//! Sends an edge down every single net of a board, and lists what comes of it: how many could not be followed and why,
//! the time it takes, and where the pins that copper joins are not those that `ecad-connect` finds.
//! Run with `cargo run --release -p ecad-sim --example edges board.kicad_pcb`. With a number before the boards, every
//! edge rises in that many picoseconds from 10 to 90 %.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use ecad_connect::{Connectivity, ItemId};
use ecad_model::{Board, NetId};
use ecad_sim::Control;
use ecad_sim::impedance::{Follower, Stackup, is_line};
use ecad_sim::signals::route::{NoRoute, Route, Wiring};
use ecad_sim::signals::{Edge, Signal};

fn main() {
    let mut files: Vec<String> = std::env::args().skip(1).collect();
    let given = files.first().and_then(|p| p.parse::<f64>().ok());
    if given.is_some() {
        files.remove(0);
    }
    let edge = Edge::from_10_to_90(given.unwrap_or(1000.0) * 1e-12);
    for file in files {
        println!("{file}");
        match ecad_kicad::load_board(Path::new(&file)) {
            Ok(loaded) => show(&loaded.board, edge),
            Err(e) => println!("  {e}"),
        }
    }
}

fn show(board: &Board, edge: Edge) {
    let stack = match Stackup::new(board) {
        Ok(stack) => stack,
        Err(problems) => return problems.iter().for_each(|p| println!("  {}", p.text)),
    };
    let mut follower = Follower::new(stack.clone());
    let connected = Connectivity::new(board);
    let nets: HashSet<NetId> = board
        .tracks
        .iter()
        .map(|t| t.net)
        .filter(|n| *n != NetId::NONE)
        .collect();
    let mut nets: Vec<NetId> = nets.into_iter().filter(|n| is_line(board, *n)).collect();
    nets.sort();
    let mut refused: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    let (mut good, mut odd, mut assumed, mut unlike) = (0, vec![], vec![], vec![]);
    let mut slowest = (0.0, 0.0, "");
    let start = Instant::now();
    let mut time = 0.0;
    for net in nets {
        let name = &*board.nets[net.0 as usize].name;
        if Signal::of(board, net).partner.is_some() {
            refused.entry("pair".into()).or_default().push(name);
            continue;
        }
        let Ok(along) = follower.along_net(board, net, None, &Control::default()) else {
            refused.entry("not followed".into()).or_default().push(name);
            continue;
        };
        let begun = Instant::now();
        let route = match Route::new(board, &stack, net, &along) {
            Ok(route) => route,
            Err(why) => {
                let why = if let NoRoute::NoReturn(_) = why {
                    "no return".into()
                } else {
                    format!("{why:?}")
                };
                refused.entry(why).or_default().push(name);
                continue;
            }
        };
        let routed = begun.elapsed().as_secs_f64();
        if route.pins.is_empty() {
            refused.entry("no pins".into()).or_default().push(name);
            continue;
        }
        let pad = |pin: usize| ItemId::Pad {
            footprint: route.pins[pin].part,
            pad: route.pins[pin].pad,
        };
        let theirs = connected.cluster_of(pad(0));
        let joined = route.joined_to(0);
        if (0..route.pins.len()).any(|pin| joined[pin] != theirs.contains(&pad(pin))) {
            unlike.push(name);
        }
        let stretches = || route.lines.iter().flat_map(|l| &l.stretches);
        let guess: f64 = stretches()
            .filter(|s| s.is_assumed && s.width > 0)
            .map(|s| s.delay)
            .sum();
        let whole: f64 = stretches().map(|s| s.delay).sum();
        let longest = stretches()
            .filter(|s| s.is_assumed && s.width > 0)
            .map(|s| s.delay)
            .fold(0.0, f64::max);
        if guess > 0.0 {
            assumed.push((guess * 1e12, longest * 1e12, whole * 1e12, name));
        }
        let wiring = Wiring {
            driver: 0,
            ohms: 25.0,
            edge,
            loads: vec![],
            buffers: None,
        };
        match route.play(&wiring, &AtomicBool::new(false)) {
            Ok(played) => {
                good += 1;
                let took = begun.elapsed().as_secs_f64();
                time += took;
                if took > slowest.0 {
                    slowest = (took, routed, name);
                }
                let values = (0..played.moments()).flat_map(|m| played.picture(m));
                let most = values.fold(0.0_f32, |a, v| a.max(v.abs()));
                if !played.is_quiet() || !most.is_finite() || most > 2.5 {
                    odd.push((name, most, played.is_quiet()));
                }
            }
            Err(why) => refused.entry(format!("{why:?}")).or_default().push(name),
        }
    }
    println!(
        "  {good} followed in {:.1} s, {:.0} ms each; {:.1} s with the impedance. Slowest {} in {:.0} ms, {:.0} to route",
        time,
        time * 1e3 / f64::from(good.max(1)),
        start.elapsed().as_secs_f64(),
        slowest.2,
        slowest.0 * 1e3,
        slowest.1 * 1e3
    );
    for (why, names) in refused {
        println!("  {:5} {why}: {}", names.len(), names[..names.len().min(6)].join(", "));
    }
    println!(
        "  {:5} joined otherwise: {:?}",
        unlike.len(),
        &unlike[..unlike.len().min(12)]
    );
    println!("  {:5} odd: {:?}", odd.len(), &odd[..odd.len().min(8)]);
    assumed.sort_by(|a, b| b.1.total_cmp(&a.1));
    println!("  {:5} with stretches without a return:", assumed.len());
    for (all, longest, whole, name) in assumed.iter().step_by((assumed.len() / 8).max(1)) {
        println!("        {longest:6.1} ps at once, {all:6.1} in all, of {whole:6.0}: {name}");
    }
}
