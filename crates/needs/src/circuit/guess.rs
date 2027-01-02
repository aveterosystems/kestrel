//! What the pins of chips are for on a board that says nothing of them and has no schematic, as one that was imported.
//! The names of the supplies tell enough to know what takes them and what makes one of the other.

use ecad_model::{NetId, PinKind};

use super::{Circuit, Sort};

/// A linear regulator has no more pins than this, with the pad under it.
const REGULATOR: usize = 9;

impl Circuit<'_> {
    pub(super) fn guess_kinds(&mut self) {
        let mut pins = self.parts.iter().flat_map(|part| &part.pins);
        if pins.any(|pin| pin.kind != PinKind::Unspecified) {
            return;
        }
        let made: Vec<Option<NetId>> = (0..self.parts.len()).map(|part| self.made_by(part)).collect();
        for (part, made) in self.parts.iter_mut().zip(made) {
            if part.sort != Sort::Chip {
                continue;
            }
            for pin in &mut part.pins {
                let net = &self.nets[pin.net.0 as usize];
                if made == Some(pin.net) {
                    pin.kind = PinKind::PowerOut;
                } else if net.volts.is_some() || net.is_ground {
                    pin.kind = PinKind::PowerIn;
                }
            }
        }
    }

    /// The lower of the two supplies of a small chip that has nothing to do with any other: a linear regulator. One
    /// that shifts levels has two supplies as well, but its signals go on to others.
    fn made_by(&self, part: usize) -> Option<NetId> {
        let own = &self.parts[part];
        if own.sort != Sort::Chip || own.pins.len() > REGULATOR {
            return None;
        }
        let volts = |net: NetId| self.nets[net.0 as usize].volts;
        let mut supplies: Vec<NetId> = own.pins.iter().map(|pin| pin.net).collect();
        supplies.retain(|&net| volts(net).is_some());
        supplies.sort_unstable();
        supplies.dedup();
        let &[a, b] = &supplies[..] else { return None };
        let is_for_others = |net: NetId| {
            let there = &self.nets[net.0 as usize];
            let others = there.pins.iter().filter(|at| at.0 != part);
            let mut sorts = others.map(|at| self.parts[at.0].sort);
            volts(net).is_none() && !there.is_ground && sorts.any(|sort| matches!(sort, Sort::Chip | Sort::Connector))
        };
        if own.pins.iter().any(|pin| is_for_others(pin.net)) {
            return None;
        }
        let (a_volts, b_volts) = (volts(a)?, volts(b)?);
        (a_volts != b_volts).then_some(if a_volts < b_volts { a } else { b })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::circuit::sketch::board;

    #[test]
    fn the_supplies_tell_a_regulator_from_what_takes_them() {
        let mut board = board(
            "J1 Conn:Screw 2 | 1=+5V 2=GND
             U1 X:MIC5219 | 1=+5V 2=GND 3=+5V 4=BYP 5=+3V3
             C1 Device:C 470p | 1=BYP 2=GND
             C2 Device:C 100n | 1=+3V3 2=GND
             U2 X:SN74LVC1T45 | 1=+3V3 2=GND 3=A 4=B 5=A 6=+5V
             U3 X:STM32 | 1=+3V3 2=GND 3=A",
        );
        for footprint in Arc::make_mut(&mut board.footprints) {
            for pad in Arc::make_mut(footprint).pads.iter_mut() {
                (pad.pin_type, pad.function) = ("".into(), None);
            }
        }
        let circuit = Circuit::read(&board, &ecad_model::Schematic::default());
        let of = |net: &str| circuit.rails(board.net(net)).pop().expect("a supply");
        assert_eq!((of("+3V3").source, of("+3V3").loads), (Some(1), vec![4, 5]));
        assert_eq!(of("+5V").loads, [1, 4]);
    }
}
