//! The loop a signal's current runs round: out of one part along the net, into another, and back along ground.

use ecad_model::{Board, NetId};
use ecad_nets::is_ground;
use ecad_sim::loops::{Loop, Passed};

/// The loop of a net between the two parts on it that are furthest apart and share a ground. The one drives it like a
/// switch, the other closes it like a capacitor, and the copper between them carries the current there and back.
/// `None` when no two parts on the net have pins on the same ground.
// shortcut: one driver and one receiver, the two furthest apart; a net with several receivers or a series resistor
// between them counts only that stretch. Follow parts in series when a real board needs it.
pub fn signal_loop(board: &Board, net: NetId) -> Option<Loop> {
    let on: Vec<usize> = (0..board.footprints.len())
        .filter(|&p| board.footprints[p].pads.iter().any(|pad| pad.net == net))
        .collect();
    let mut best: Option<(i128, Loop)> = None;
    for (i, &first) in on.iter().enumerate() {
        for &second in &on[i + 1..] {
            let Some(ground) = shared_ground(board, first, second) else {
                continue;
            };
            let apart = distance(board, first, second);
            if best.as_ref().is_some_and(|(far, _)| *far >= apart) {
                continue;
            }
            let side = |part: usize, drives: bool| {
                let pads = |wanted: NetId| -> Vec<usize> {
                    let all = &board.footprints[part].pads;
                    (0..all.len()).filter(|&n| all[n].net == wanted).collect()
                };
                let (signal, earth) = (pads(net), pads(ground));
                let (enters, leaves) = if drives { (earth, signal) } else { (signal, earth) };
                Passed { part, enters, leaves }
            };
            let found = Loop {
                switches: vec![side(first, true)],
                capacitors: vec![side(second, false)],
            };
            best = Some((apart, found));
        }
    }
    best.map(|(_, found)| found)
}

/// A ground net that both parts have pins on.
fn shared_ground(board: &Board, first: usize, second: usize) -> Option<NetId> {
    let grounds = |part: usize| {
        let pads = &board.footprints[part].pads;
        let named = |net: NetId| board.nets.get(net.0 as usize).is_some_and(|n| is_ground(&n.name));
        pads.iter().map(|p| p.net).filter(move |&n| named(n))
    };
    grounds(first).find(|&net| grounds(second).any(|other| other == net))
}

/// The square of the distance between two parts, in square nanometres.
fn distance(board: &Board, first: usize, second: usize) -> i128 {
    let [a, b] = [first, second].map(|p| board.footprints[p].place.at);
    let (x, y) = (i128::from(a.x - b.x), i128::from(a.y - b.y));
    x * x + y * y
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::sketch;

    #[test]
    fn a_signal_runs_between_the_parts_furthest_apart_and_back_on_their_ground() {
        let board = sketch::board(
            "
            U1 Lib:Chip | CLK=CLK GND=GND
            U2 Lib:Chip | IN=CLK GND=GND
            R1 Resistor_SMD:R_0402_1005Metric 10k | 1=CLK 2=+3V3
            J1 Lib:Header | 1=CLK 2=AGND",
        );
        let net = board.net("CLK").unwrap();
        let found = signal_loop(&board, net).unwrap();
        let driver = &found.switches[0];
        assert_eq!(
            (driver.part, driver.enters.clone(), driver.leaves.clone()),
            (0, vec![1], vec![0])
        );
        let receiver = &found.capacitors[0];
        assert_eq!(
            (receiver.part, receiver.enters.clone(), receiver.leaves.clone()),
            (1, vec![0], vec![1])
        );
        assert_eq!(
            signal_loop(&board, board.net("+3V3").unwrap()),
            None,
            "only R1 is on it"
        );
    }
}
