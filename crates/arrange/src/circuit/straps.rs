//! Pull-ups, straps and the like, which belong beside the pin that they serve.
//!
//! O. Lathrop, "Rules and guidelines for drawing good schematics" (Electrical Engineering Stack Exchange, answer 28255),
//! asks for what works together to be drawn together. A resistor from a supply to a pin of one chip only works with that
//! chip, whatever block it was given to.

use super::{Circuit, NetKind, Piece};

/// Puts each resistor or capacitor between a supply or ground and pins of a single chip into the block of that chip.
/// With `keeps_all` no block loses its last part.
pub(super) fn to_their_chips(circuit: &mut Circuit, keeps_all: bool) {
    for n in 0..circuit.pieces.len() {
        let Some(chip) = chip_of(circuit, n) else { continue };
        let own = &circuit.pieces[n];
        let has_others = || {
            let mut pieces = circuit.pieces.iter().enumerate();
            pieces.any(|(other, piece)| other != n && !piece.is_sign() && piece.is_with(own))
        };
        if !keeps_all || has_others() {
            circuit.pieces[n].group = circuit.pieces[chip].group.clone();
        }
    }
}

/// The only chip at the signal end of a part, if that is in another block.
fn chip_of(circuit: &Circuit, n: usize) -> Option<usize> {
    let own = &circuit.pieces[n];
    let [Some(a), Some(b)] = own.pins.iter().map(|pin| pin.net).collect::<Vec<_>>()[..] else {
        return None;
    };
    let is_signal = |net: usize| circuit.nets[net].kind == NetKind::Signal && !circuit.is_supply(net);
    let signal = match (is_signal(a), is_signal(b)) {
        (true, false) => a,
        (false, true) => b,
        _ => return None,
    };
    let is_on = |piece: &Piece| piece.pins.iter().any(|pin| pin.net == Some(signal));
    let others = circuit.pieces.iter().enumerate();
    let mut others = others.filter(|(other, piece)| *other != n && !piece.is_sign() && is_on(piece));
    let (Some((chip, piece)), None) = (others.next(), others.next()) else {
        return None;
    };
    let fits = matches!(own.letters(), "R" | "C") && piece.letters() == "U" && piece.section == own.section;
    let is_all_here = circuit.nets[signal].islands.is_empty();
    (fits && is_all_here && piece.group.is_some() && piece.group != own.group).then_some(chip)
}
