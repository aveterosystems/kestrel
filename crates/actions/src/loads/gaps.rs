//! What the loads leave out, so that no answer looks better than it is only because something was forgotten.

use std::collections::BTreeMap;

use ecad_model::{Board, NetId, Schematic};
use ecad_needs::{Circuit, is_connector};
use ecad_nets::net_short;
use ecad_sim::{Demand, Setup};

use crate::words::{listed, trimmed};

/// Less than this, in watts, warms no part that anyone would look at.
const LITTLE: f64 = 0.01;

/// What a part seems to give too much because its figures are rounded.
const ROUNDED: f64 = 0.02;

/// One line for each thing that is missing.
pub fn gaps(board: &Board, schematic: &Schematic, setup: &Setup) -> Vec<String> {
    let circuit = Circuit::read(board, schematic);
    let mut out: Vec<String> = unloaded(&circuit, board, setup).into_iter().collect();
    out.extend(unfed(&circuit, board, setup));
    out.extend(unbalanced(&circuit, board, setup));
    out
}

/// Supplies of the design that nothing takes current from.
fn unloaded(circuit: &Circuit, board: &Board, setup: &Setup) -> Option<String> {
    let nets = (1..board.nets.len()).map(|net| NetId(net as _));
    let name = |net: NetId| &*board.nets[net.0 as usize].name;
    let is_open = |net: NetId| !setup.loads.iter().any(|load| load.from.net == name(net));
    let rails = circuit.rails(nets).into_iter();
    let open = rails.filter(|rail| rail.volts.is_some() && rail.source.is_some() && is_open(rail.net));
    let open: Vec<String> = open.map(|rail| net_short(name(rail.net))).collect();
    (!open.is_empty()).then(|| format!("Nothing takes current yet from {}.", listed(open, 8)))
}

/// The part that takes the current which a source gives: the regulator behind a coil.
fn taker(circuit: &Circuit, board: &Board, source: &str, net: &str) -> String {
    let place = board.footprints.iter().position(|part| part.reference() == source);
    let behind = place
        .zip(board.net(net))
        .and_then(|(place, net)| circuit.regulator(place, net));
    let behind = behind.and_then(|at| board.footprints.get(at));
    behind.map_or(source, |part| part.reference()).to_owned()
}

/// Parts that feed a net and take nothing themselves, whose input is forgotten then.
fn unfed(circuit: &Circuit, board: &Board, setup: &Setup) -> Vec<String> {
    let takes = |part: &str, net: &str| {
        let mut loads = setup.loads.iter();
        loads.any(|load| load.from.part == part && load.from.net != net)
    };
    let sources = setup.sources.iter().filter(|source| !is_connector(&source.from.part));
    let open = sources.filter(|source| {
        let (part, net) = (&*source.from.part, &*source.from.net);
        !takes(part, net) && !takes(&taker(circuit, board, part, net), net)
    });
    open.map(|source| {
        format!(
            "{} feeds {} and takes nothing, so the current into it is missing.",
            source.from.part,
            net_short(&source.from.net)
        )
    })
    .collect()
}

/// Parts that take more than they pass on and give off no heat, and parts that give more than they take.
fn unbalanced(circuit: &Circuit, board: &Board, setup: &Setup) -> Vec<String> {
    let volts = |net: &str| {
        setup
            .sources
            .iter()
            .find(|s| s.from.net == net)
            .map_or(0., |s| s.volts.abs())
    };
    let watts = |net: &str, draws: Demand| match draws {
        Demand::Amps(amps) => amps * volts(net),
        Demand::Watts(watts) => watts,
    };
    // What each part takes, and what it gives.
    let mut passed: BTreeMap<String, [f64; 2]> = BTreeMap::new();
    for load in &setup.loads {
        passed.entry(load.from.part.clone()).or_default()[0] += watts(&load.from.net, load.draws);
    }
    for source in setup.sources.iter().filter(|source| !is_connector(&source.from.part)) {
        let loads = setup.loads.iter().filter(|load| load.from.net == source.from.net);
        let given: f64 = loads.map(|load| watts(&load.from.net, load.draws)).sum();
        let part = match passed.contains_key(&source.from.part) {
            true => source.from.part.clone(),
            false => taker(circuit, board, &source.from.part, &source.from.net),
        };
        // Several of them on one net share it.
        let sharing = setup.sources.iter().filter(|other| other.from.net == source.from.net);
        passed.entry(part).or_default()[1] += given / sharing.count() as f64;
    }
    // What a connector takes is given off elsewhere.
    let passed = passed.into_iter().filter(|(part, _)| !is_connector(part));
    let is_warm = |part: &str| setup.parts.iter().any(|warm| warm.part == part);
    let one = passed.filter_map(|(part, [taken, given])| match taken - given {
        left if left > LITTLE && !is_warm(&part) => Some(format!(
            "{part} takes {} W that it doesn't pass on, and has no heat set.",
            trimmed(left, 2)
        )),
        // One that takes nothing at all is told of as unfed.
        left if left < -LITTLE.max(given * ROUNDED) && taken > 0. => Some(format!(
            "{part} gives {} W and takes only {} W.",
            trimmed(given, 2),
            trimmed(taken, 2)
        )),
        _ => None,
    });
    one.collect()
}
