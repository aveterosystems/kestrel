//! What the loads leave out, so that no answer looks better than it is only because something was forgotten.

use std::collections::BTreeMap;

use ecad_model::{Board, NetId, Schematic};
use ecad_needs::{Circuit, is_connector};
use ecad_nets::net_short;
use ecad_sim::{Demand, Setup};

use crate::words::{listed, trimmed};

/// Less than this, in watts, warms no part that anyone would look at.
const LITTLE: f64 = 0.01;

/// One line for each thing that is missing.
pub(crate) fn gaps(board: &Board, schematic: &Schematic, setup: &Setup) -> Vec<String> {
    let circuit = Circuit::read(board, schematic);
    let mut out: Vec<String> = unloaded(&circuit, board, setup).into_iter().collect();
    out.extend(unfed(&circuit, board, setup));
    out.extend(cold(&circuit, board, setup));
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

/// Parts that take more than they pass on, and give off no heat.
fn cold(circuit: &Circuit, board: &Board, setup: &Setup) -> Vec<String> {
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
    let mut left: BTreeMap<String, f64> = BTreeMap::new();
    for load in &setup.loads {
        *left.entry(load.from.part.clone()).or_default() += watts(&load.from.net, load.draws);
    }
    for source in setup.sources.iter().filter(|source| !is_connector(&source.from.part)) {
        let loads = setup.loads.iter().filter(|load| load.from.net == source.from.net);
        let given: f64 = loads.map(|load| watts(&load.from.net, load.draws)).sum();
        let part = match left.contains_key(&source.from.part) {
            true => source.from.part.clone(),
            false => taker(circuit, board, &source.from.part, &source.from.net),
        };
        *left.entry(part).or_default() -= given;
    }
    let is_cold = |part: &str| !setup.parts.iter().any(|warm| warm.part == part);
    // What a connector takes is given off elsewhere.
    let left = left
        .into_iter()
        .filter(|(part, _)| !is_connector(part) && is_cold(part));
    left.filter(|(_, watts)| *watts > LITTLE)
        .map(|(part, watts)| {
            let watts = trimmed(watts, 2);
            format!("{part} takes {watts} W that it doesn't pass on, and has no heat set.")
        })
        .collect()
}
