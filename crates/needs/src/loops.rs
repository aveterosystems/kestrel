//! The loops that converters switch their current in, from the needs of a circuit, ready to have their inductance
//! worked out.

use ecad_model::Board;
use ecad_sim::loops::{Loop, Passed};

use crate::{Ask, Need, PinName, part_with};

/// Every loop on a board that its needs tell of. Capacitors at the same switches are in one loop. A loop whose parts
/// aren't on the board, or whose pads don't lead from part to part, is left out.
pub fn switching_loops(board: &Board, needs: &[Need]) -> Vec<Loop> {
    let mut loops: Vec<Loop> = vec![];
    for need in needs {
        let Ask::Loop { pads } = &need.ask else { continue };
        let Some((switches, capacitor)) = read(board, pads) else {
            continue;
        };
        match loops.iter_mut().find(|other| other.switches == switches) {
            Some(same) if same.capacitors.contains(&capacitor) => {}
            Some(same) => same.capacitors.push(capacitor),
            None => loops.push(Loop {
                switches,
                capacitors: vec![capacitor],
            }),
        }
    }
    loops
}

/// The switches and the capacitor that the pads of a loop belong to. It begins and ends at the capacitor.
fn read(board: &Board, pads: &[PinName]) -> Option<(Vec<Passed>, Passed)> {
    let [first, between @ .., last] = pads else {
        return None;
    };
    let is_whole = !between.is_empty() && between.len().is_multiple_of(2);
    let switches = between
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[enters, leaves]| passed(board, enters, leaves));
    let switches: Vec<Passed> = switches.collect::<Option<_>>().filter(|_| is_whole)?;
    let capacitor = passed(board, last, first)?;
    let net = |passed: &Passed, pads: &[usize]| Some(board.footprints[passed.part].pads[*pads.first()?].net);
    let round: Vec<&Passed> = [&capacitor].into_iter().chain(&switches).chain([&capacitor]).collect();
    let is_joined = round
        .windows(2)
        .all(|two| net(two[0], &two[0].leaves) == net(two[1], &two[1].enters));
    is_joined.then_some((switches, capacitor))
}

/// A part with the pads the current goes through. Pins of one name on one net share it.
fn passed(board: &Board, enters: &PinName, leaves: &PinName) -> Option<Passed> {
    if enters.part != leaves.part {
        return None;
    }
    let part = part_with(board, &enters.part)?;
    let pads = &board.footprints[part].pads;
    let alike = |name: &PinName| -> Option<Vec<usize>> {
        let one = pads.iter().find(|pad| pad.number == name.number)?;
        let is_alike = |pad: &ecad_model::Pad| {
            let has_name = pad.function.as_ref().is_some_and(|f| !f.is_empty()) && pad.function == one.function;
            pad.net == one.net && (pad.number == one.number || has_name)
        };
        Some((0..pads.len()).filter(|&n| is_alike(&pads[n])).collect())
    };
    Some(Passed {
        part,
        enters: alike(enters)?,
        leaves: alike(leaves)?,
    })
}

#[cfg(test)]
mod tests {
    use ecad_model::Schematic;

    use super::*;
    use crate::circuit::sketch;
    use crate::{Corrections, find, merge};

    /// Each loop as `switches / capacitors`, a part as the names of the pads it is entered and left by.
    fn loops(lines: &str) -> Vec<String> {
        let board = sketch::board(lines);
        let needs = merge(&find(&board, &Schematic::default()).needs, &Corrections::default());
        let say = |passed: &Passed| {
            let part = &board.footprints[passed.part];
            let numbers = |pads: &[usize]| {
                pads.iter()
                    .map(|&p| &*part.pads[p].number)
                    .collect::<Vec<_>>()
                    .join("+")
            };
            format!(
                "{} {}-{}",
                part.reference(),
                numbers(&passed.enters),
                numbers(&passed.leaves)
            )
        };
        let all = |parts: &[Passed]| parts.iter().map(say).collect::<Vec<_>>().join(", ");
        let found = switching_loops(&board, &needs);
        found
            .iter()
            .map(|l| format!("{} / {}", all(&l.switches), all(&l.capacitors)))
            .collect()
    }

    #[test]
    fn capacitors_at_one_chip_share_its_loop() {
        let buck = "
            U1 Lib:Buck | VIN=+12V! VIN=+12V! SW=SW GND=GND
            L1 Device:L 4.7u | 1=SW 2=+5V
            C1 Device:C 10u | 1=+12V 2=GND
            C2 Device:C 100n | 1=GND 2=+12V
            C3 Device:C 22u | 1=+5V 2=GND";
        assert_eq!(loops(buck), ["U1 1+2-4 / C2 1-2, C1 2-1"]);
    }

    #[test]
    fn the_current_goes_through_both_transistors_or_the_diode() {
        let transistors = "
            U1 Lib:Controller | VIN=+12V! HG=HG LG=LG GND=GND
            Q1 Device:Q_NMOS | G=HG D=+12V S=SW
            Q2 Device:Q_NMOS | G=LG D=SW S=GND
            L1 Device:L 4.7u | 1=SW 2=+5V
            C1 Device:C 10u | 1=+12V 2=GND
            C2 Device:C 22u | 1=+5V 2=GND";
        assert_eq!(loops(transistors), ["Q1 2-3, Q2 2-3 / C1 2-1"]);
        let boost = "
            U1 Lib:Boost | VIN=+3V3! SW=SW FB=FB GND=GND
            L1 Device:L 4.7u | 1=+3V3 2=SW
            D1 Device:D_Schottky | A=SW K=+12V
            C1 Device:C 10u | 1=+3V3 2=GND
            C2 Device:C 22u | 1=+12V 2=GND";
        assert_eq!(loops(boost), ["D1 2-1, U1 2-4 / C2 2-1"]);
    }

    #[test]
    fn a_linear_regulator_has_no_loop() {
        let linear = "
            U1 Regulator_Linear:AMS1117 | VI=+5V! GND=GND VO=+3V3^
            C1 Device:C 10u | 1=+5V 2=GND
            C2 Device:C 10u | 1=+3V3 2=GND";
        assert!(loops(linear).is_empty());
    }
}
