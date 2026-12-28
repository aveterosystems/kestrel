//! Where the nets begin that are on the sheet already.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Item, Net as OldNet, Nets, Page, net_short};

use super::kinds::Supplies;
use super::pieces::pieces_of;
use super::{Circuit, Net, Origin};
use crate::symbols::Flag;

/// For each net of a sheet the symbol where it begins, and which of its pins. `again` are symbols that don't count.
pub(super) fn beginnings(
    page: &Page,
    nets: &Nets,
    again: &[usize],
    supplies: &Supplies,
) -> HashMap<OldNet, (usize, usize)> {
    let (circuit, known) = circuit_of(page, nets, again, supplies);
    let begin = |(n, &net): (usize, &OldNet)| {
        let piece = &circuit.pieces[circuit.origins.of[n]?];
        let Origin::Again(symbol) = piece.origin else {
            return None;
        };
        Some((net, (symbol, piece.pins.iter().position(|pin| pin.net == Some(n))?)))
    };
    known.iter().enumerate().filter_map(begin).collect()
}

/// All that is on a sheet as a circuit, as if every part of it was to be drawn again.
pub(crate) fn on_page(page: &Page, nets: &Nets) -> Circuit {
    circuit_of(page, nets, &[], &Supplies::of(&[], page.sheet())).0
}

/// The circuit of a sheet without some symbols, and which net of the schematic each net of it is.
fn circuit_of(page: &Page, nets: &Nets, again: &[usize], supplies: &Supplies) -> (Circuit, Vec<OldNet>) {
    let all: Vec<usize> = (0..page.sheet().symbols.len()).filter(|n| !again.contains(n)).collect();
    let mut pieces = pieces_of(&[], &[], page, &all, &HashMap::new(), None);
    let mut known: Vec<OldNet> = Vec::new();
    let mut places: HashMap<OldNet, usize> = HashMap::new();
    for piece in &mut pieces {
        let Origin::Again(symbol) = piece.origin else { continue };
        for (k, pin) in piece.pins.iter_mut().enumerate() {
            pin.net = nets.net(page.instance, Item::Pin(symbol as u32, k as u32)).map(|net| {
                *places.entry(net).or_insert_with(|| {
                    known.push(net);
                    known.len() - 1
                })
            });
        }
    }
    let as_net = |&net: &OldNet| {
        let name: Arc<str> = net_short(nets.name(net)).into();
        Net {
            kind: supplies.kind(&name),
            name,
            flag: Flag::Label(LabelKind::Local),
            is_named: true,
            is_telling: true,
            is_wired: false,
            others: Vec::new(),
            islands: Vec::new(),
        }
    };
    (Circuit::new(pieces, known.iter().map(as_net).collect()), known)
}
