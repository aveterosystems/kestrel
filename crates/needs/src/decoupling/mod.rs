//! The decoupling of one load: the capacitors between its supply and ground, with their figures, and what feeds the
//! supply, ready to have its impedance worked out.
//!
//! - `figures`: a capacitor's own resistance and inductance, from its fields or its case

mod figures;

use std::collections::HashMap;

use ecad_model::{Board, NetId};
use ecad_nets::is_ground;
use ecad_sim::decoupling::{Capacitor, Network, Regulator};
use ecad_sim::loops::Passed;

pub use figures::{Given, USUAL_ESR};

/// A load's network, and what was taken for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Decoupling {
    pub network: Network,
    /// For each capacitor of the network, in its order.
    pub figures: Vec<Figures>,
    /// Capacitors of the supply that aren't in it, by their place on the board, with what to do.
    pub left_out: Vec<(usize, &'static str)>,
}

/// Where a capacitor's figures are from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Figures {
    /// Such as 0402.
    pub case: Option<String>,
    pub esr: Given,
    pub esl: Given,
}

/// The network of the part at `load` on `supply`, fed by the part at `source` with the resistance and inductance of
/// `regulator`. `None` when the load has no pin on the supply or on ground.
pub fn decoupling(
    board: &Board,
    supply: NetId,
    load: usize,
    source: Option<usize>,
    regulator: [f64; 2],
) -> Option<Decoupling> {
    let ground = ground_of(board, supply, load)?;
    let load = passed(board, load, [supply, ground], false)?;
    let mut out = Decoupling {
        network: Network {
            supply,
            ground,
            capacitors: vec![],
            regulator: Regulator {
                passed: source
                    .filter(|s| *s != load.part)
                    .and_then(|s| passed(board, s, [supply, ground], true)),
                ohms: regulator[0],
                henries: regulator[1],
            },
            load,
        },
        figures: vec![],
        left_out: vec![],
    };
    for part in capacitors(board, supply, ground) {
        add(board, part, &mut out);
    }
    Some(out)
}

/// Puts a capacitor in the network, or says why it is left out.
fn add(board: &Board, part: usize, out: &mut Decoupling) {
    let footprint = &board.footprints[part];
    let Some(farads) = figures::farads(footprint) else {
        out.left_out.push((part, "Its value isn't a capacitance. Give it one."));
        return;
    };
    let (ohms, esr) = figures::esr(footprint);
    if figures::is_polarised(footprint) && esr != Given::Field {
        out.left_out
            .push((part, "Electrolytic or tantalum. Give its ESR in a field."));
        return;
    }
    let (henries, esl) = figures::esl(footprint);
    let Some(passed) = passed(board, part, [out.network.supply, out.network.ground], true) else {
        return;
    };
    out.network.capacitors.push(Capacitor {
        passed,
        farads,
        ohms,
        henries,
    });
    out.figures.push(Figures {
        case: figures::case(footprint).map(str::to_owned),
        esr,
        esl,
    });
}

/// The ground that most capacitors of the supply go to, or else the load's own.
fn ground_of(board: &Board, supply: NetId, load: usize) -> Option<NetId> {
    let is_earth = |net: NetId| board.nets.get(net.0 as usize).is_some_and(|n| is_ground(&n.name));
    let mut counts: HashMap<NetId, usize> = HashMap::new();
    for part in board.footprints.iter().filter(|f| letters(f.reference()) == "C") {
        let nets: Vec<NetId> = part.pads.iter().map(|p| p.net).collect();
        if nets.contains(&supply) {
            nets.iter()
                .filter(|&&n| is_earth(n))
                .for_each(|&n| *counts.entry(n).or_default() += 1);
        }
    }
    let most = counts
        .into_iter()
        .max_by_key(|&(net, count)| (count, std::cmp::Reverse(net.0)));
    most.map(|(net, _)| net).or_else(|| {
        board
            .footprints
            .get(load)?
            .pads
            .iter()
            .map(|p| p.net)
            .find(|&n| is_earth(n))
    })
}

/// Capacitors with all their pads on the supply and ground, and at least one on each.
fn capacitors(board: &Board, supply: NetId, ground: NetId) -> Vec<usize> {
    let is_ours = |part: &ecad_model::Footprint| {
        let nets = || part.pads.iter().map(|p| p.net);
        letters(part.reference()) == "C"
            && nets().all(|n| n == supply || n == ground)
            && nets().any(|n| n == supply)
            && nets().any(|n| n == ground)
    };
    (0..board.footprints.len())
        .filter(|&p| is_ours(&board.footprints[p]))
        .collect()
}

/// A part that feeds the load, entered by its pads on ground and left by those on the supply, or the load itself, the
/// other way round.
fn passed(board: &Board, part: usize, [supply, ground]: [NetId; 2], feeds: bool) -> Option<Passed> {
    let pads = &board.footprints.get(part)?.pads;
    let on = |net: NetId| -> Vec<usize> { (0..pads.len()).filter(|&n| pads[n].net == net).collect() };
    let (to_supply, to_ground) = (on(supply), on(ground));
    if to_supply.is_empty() || to_ground.is_empty() {
        return None;
    }
    let (enters, leaves) = if feeds {
        (to_ground, to_supply)
    } else {
        (to_supply, to_ground)
    };
    Some(Passed { part, enters, leaves })
}

fn letters(reference: &str) -> &str {
    reference.trim_end_matches(|c: char| !c.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::sketch;

    #[test]
    fn a_load_gets_the_capacitors_between_its_supply_and_ground() {
        let board = sketch::board(
            "
            U1 Lib:Chip | VDD=+3V3 VDD=+3V3 GND=GND
            U2 Lib:Ldo | IN=+5V OUT=+3V3 GND=GND
            C1 Capacitor_SMD:C_0402_1005Metric 100n | 1=+3V3 2=GND
            C2 Capacitor_SMD:C_0805_2012Metric 10u | 1=GND 2=+3V3
            C3 Capacitor_SMD:CP_Elec_6.3x5.4 100u | 1=+3V3 2=GND
            C4 Capacitor_SMD:C_0402_1005Metric 100n | 1=+5V 2=GND
            C5 Capacitor_SMD:C_0603_1608Metric DNP | 1=+3V3 2=GND",
        );
        let supply = board.net("+3V3").unwrap();
        let found = decoupling(&board, supply, 0, Some(1), [1e-3, 20e-9]).unwrap();
        let network = &found.network;
        assert_eq!(network.ground, board.net("GND").unwrap());
        assert_eq!(
            (network.load.enters.clone(), network.load.leaves.clone()),
            (vec![0, 1], vec![2])
        );
        let regulator = network.regulator.passed.as_ref().unwrap();
        assert_eq!((regulator.enters.clone(), regulator.leaves.clone()), (vec![2], vec![1]));
        let parts: Vec<usize> = network.capacitors.iter().map(|c| c.passed.part).collect();
        assert_eq!(parts, [2, 3]);
        // Entered from ground, whichever pad that is.
        assert_eq!(network.capacitors[1].passed.enters, [0]);
        assert_eq!(network.capacitors[0].farads, 100e-9);
        assert_eq!(found.figures[0].case.as_deref(), Some("0402"));
        assert_eq!(
            (found.figures[0].esl, found.figures[1].esl),
            (Given::Fitted, Given::Measured)
        );
        assert_eq!(network.capacitors[1].henries, 1.05e-9);
        assert_eq!(found.figures[0].esr, Given::Assumed);
        let left: Vec<usize> = found.left_out.iter().map(|l| l.0).collect();
        assert_eq!(left, [4, 6]);
    }
}
