//! Where each net begins: the part that drives it or that a supply comes in by.
//!
//! Symbols say which pins are outputs. What passes a supply on, such as a coil, a fuse or a switch, says nothing of
//! the kind, so that goes by what is at its other end. The order in which the signs count is our own choice.

use std::collections::BTreeSet;

use ecad_model::PinKind;

use super::{Circuit, NetKind, Piece};

/// Where the nets of a circuit begin.
#[derive(Clone, Debug, Default)]
pub(crate) struct Origins {
    /// For each net a place in [`Circuit::pieces`], or the best guess where nothing drives it. `None` where only
    /// signs of KiCad's own are on it.
    pub of: Vec<Option<usize>>,
    /// The nets that really begin there.
    pub known: BTreeSet<usize>,
    /// The connectors that supplies come in by.
    pub inputs: BTreeSet<usize>,
}

impl Origins {
    pub fn of(circuit: &Circuit) -> Self {
        let begin = |net: usize| {
            let on = (0..circuit.pieces.len()).filter_map(|n| Some((sign(circuit, n, net)?, n)));
            on.max_by_key(|&(sign, n)| (sign, std::cmp::Reverse(n)))
        };
        let begins: Vec<Option<(Sign, usize)>> = (0..circuit.nets.len()).map(begin).collect();
        // What is on the sheet already begins there, unless something drives it here.
        let is_new = |net: usize| circuit.nets[net].islands.is_empty();
        let supplies = (0..circuit.nets.len()).filter(|&net| is_supply(circuit, net) && is_new(net));
        let inputs: BTreeSet<usize> = supplies
            .filter_map(|net| match begins[net]? {
                (Sign::ThroughFromConnector, n) => before(circuit, &circuit.pieces[n], net)
                    .into_iter()
                    .find_map(|net| connector_on(circuit, net)),
                (Sign::Connector | Sign::ConnectorAndUse, n) => Some(n),
                _ => None,
            })
            .collect();
        // A ground comes in by the same connector as the first supply.
        let ground = |net: usize| inputs.iter().copied().find(|&n| is_on(&circuit.pieces[n], net));
        let of = |(net, begin): (usize, &Option<(Sign, usize)>)| match circuit.nets[net].kind {
            NetKind::Ground => ground(net)
                .or_else(|| connector_on(circuit, net))
                .or(begin.map(|b| b.1)),
            _ => begin.map(|begin| begin.1),
        };
        let is_known = |begin: &Option<(Sign, usize)>| begin.is_some_and(|begin| begin.0 > Sign::Use);
        let is_driven = |begin: &Option<(Sign, usize)>| begin.is_some_and(|begin| begin.0 >= Sign::CoilFromChip);
        let known = begins.iter().enumerate();
        let known = known.filter(|(net, begin)| is_known(begin) && (is_new(*net) || is_driven(begin)));
        Self {
            of: begins.iter().enumerate().map(of).collect(),
            known: known.map(|(net, _)| net).collect(),
            inputs,
        }
    }
}

/// What speaks for a net beginning at a part, from the weakest sign on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Sign {
    /// It's only on the net.
    None,
    /// It takes its supply from the net.
    Use,
    /// A connector, with parts of its own group that take their supply there, so that it may well pass it on.
    ConnectorAndUse,
    Connector,
    ThroughFromConnector,
    /// A coil between a chip and the net, as at the output of a switching supply, whatever its symbol says of the pin.
    CoilFromChip,
    ThroughFromOutput,
    Output,
}

/// What speaks for a net beginning at a part. `None` if the part isn't on it.
fn sign(circuit: &Circuit, n: usize, net: usize) -> Option<Sign> {
    let piece = &circuit.pieces[n];
    if piece.is_sign() || !is_on(piece, net) {
        return None;
    }
    let before = before(circuit, piece, net);
    let has_output = |net: &usize| circuit.pieces.iter().any(|piece| has(piece, *net, &OUTPUTS));
    let is_used = || {
        let group = circuit.pieces.iter().filter(|other| other.is_with(piece));
        group.into_iter().any(|other| has(other, net, &[PinKind::PowerIn]))
    };
    Some(match () {
        () if !piece.is_connector() && has(piece, net, &OUTPUTS) => Sign::Output,
        () if before.iter().any(has_output) => Sign::ThroughFromOutput,
        () if piece.letters() == "L" && before.iter().any(|&net| is_switched(circuit, net)) => Sign::CoilFromChip,
        () if before.iter().any(|&net| connector_on(circuit, net).is_some()) => Sign::ThroughFromConnector,
        () if piece.is_connector() && !is_used() => Sign::Connector,
        () if piece.is_connector() => Sign::ConnectorAndUse,
        () if has(piece, net, &[PinKind::PowerIn]) => Sign::Use,
        () => Sign::None,
    })
}

/// Whether a net is a signal at a chip.
fn is_switched(circuit: &Circuit, net: usize) -> bool {
    let is_chip = |piece: &Piece| piece.letters() == "U" && is_on(piece, net);
    circuit.nets[net].kind == NetKind::Signal && !is_supply(circuit, net) && circuit.pieces.iter().any(is_chip)
}

/// Whether parts take their supply from a net, whatever it's called.
pub(crate) fn is_supply(circuit: &Circuit, net: usize) -> bool {
    match circuit.nets[net].kind {
        NetKind::Supply => true,
        NetKind::Ground => false,
        NetKind::Signal => circuit.pieces.iter().any(|piece| has(piece, net, &[PinKind::PowerIn])),
    }
}

const OUTPUTS: [PinKind; 2] = [PinKind::PowerOut, PinKind::Output];

fn is_on(piece: &Piece, net: usize) -> bool {
    piece.pins.iter().any(|pin| pin.net == Some(net))
}

fn has(piece: &Piece, net: usize, kinds: &[PinKind]) -> bool {
    let mut pins = std::iter::zip(&piece.pins, piece.pin_defs());
    !piece.is_sign() && pins.any(|(pin, def)| pin.net == Some(net) && kinds.contains(&def.kind))
}

fn connector_on(circuit: &Circuit, net: usize) -> Option<usize> {
    let mut pieces = circuit.pieces.iter();
    pieces.position(|piece| piece.is_connector() && is_on(piece, net))
}

/// The nets that a part passes on to this one, if it's of a kind that does.
fn before(circuit: &Circuit, piece: &Piece, net: usize) -> Vec<usize> {
    let kind = |net: usize| circuit.nets[net].kind;
    let pins: Vec<_> = std::iter::zip(&piece.pins, piece.pin_defs()).collect();
    let passes_on = match piece.letters() {
        "L" | "F" | "FB" | "FL" | "SW" | "R" => true,
        // The gate says nothing about where a supply comes from.
        "Q" => pins
            .iter()
            .any(|(pin, def)| pin.net == Some(net) && def.kind != PinKind::Input),
        "D" => pins.iter().any(|(pin, def)| pin.net == Some(net) && &*def.name == "K"),
        _ => false,
    };
    let others = pins.iter().filter(|(_, def)| def.kind != PinKind::Input);
    let others = others.filter_map(|(pin, _)| pin.net).filter(|&other| other != net);
    // From a signal a resistor only pulls up.
    let is_before =
        |&other: &usize| kind(other) != NetKind::Ground && (piece.letters() != "R" || kind(other) == NetKind::Supply);
    others.filter(|_| passes_on).filter(is_before).collect()
}
