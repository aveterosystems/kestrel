//! What the schematic says about its sheets and symbols, and how its nets match those of the board.

use std::{collections::HashMap, sync::Arc};

use ecad_model::{Board, NetId, Schematic};
use ecad_nets::{Nets, Page};

use crate::design::{facts::SheetLine, names::by_name};

/// The symbols of each reference: the use of the sheet, and the symbol's place on it.
type Symbols = HashMap<Arc<str>, Vec<(usize, u32)>>;

pub(crate) fn symbols(schematic: &Schematic) -> Symbols {
    let mut symbols = Symbols::new();
    for page in (0..schematic.instances.len()).filter_map(|i| Page::new(schematic, i)) {
        for (i, symbol) in (0..).zip(page.sheet().symbols.iter()) {
            let name = page.reference(symbol);
            // Power symbols and the like are not parts.
            if !name.starts_with('#') {
                symbols.entry(name.into()).or_default().push((page.instance, i));
            }
        }
    }
    symbols
}

/// Every use of a sheet under its parent, in page order, with how many parts it has.
pub(crate) fn sheet_list(schematic: &Schematic, symbols: &Symbols) -> Vec<SheetLine> {
    let mut parts = vec![0; schematic.instances.len()];
    for uses in symbols.values() {
        let mut sheets: Vec<usize> = uses.iter().map(|u| u.0).collect();
        sheets.dedup();
        sheets.into_iter().for_each(|i| parts[i] += 1);
    }
    let mut children: HashMap<Option<usize>, Vec<usize>> = HashMap::new();
    for (i, instance) in schematic.instances.iter().enumerate() {
        children.entry(instance.parent).or_default().push(i);
    }
    let mut list = vec![];
    let mut todo = vec![(None, 0)];
    while let Some((at, deep)) = todo.pop() {
        if let Some(at) = at {
            list.push(SheetLine {
                at,
                deep: deep - 1,
                parts: parts[at],
            });
        }
        let mut next = children.remove(&at).unwrap_or_default();
        next.sort_by(|a, b| by_name(&schematic.instances[*a].page, &schematic.instances[*b].page));
        todo.extend(next.into_iter().rev().map(|i| (Some(i), deep + 1)));
    }
    list
}

/// The board's net for each net of the schematic, which go by the same names.
pub(super) fn board_nets(board: &Board, drawn: &Nets) -> Vec<NetId> {
    let named: HashMap<&str, NetId> = (1..)
        .map(NetId)
        .zip(board.nets.iter().skip(1))
        .map(|(id, net)| (&*net.name, id))
        .collect();
    drawn
        .all()
        .map(|n| named.get(drawn.name(n)).copied().unwrap_or(NetId::NONE))
        .collect()
}

pub(super) fn sheets_of_nets(drawn: &Nets, net_of: &[NetId]) -> HashMap<NetId, Vec<usize>> {
    let mut sheets_of = HashMap::new();
    for (n, &net) in drawn.all().zip(net_of).filter(|(_, net)| **net != NetId::NONE) {
        let mut sheets: Vec<usize> = drawn.items(n).iter().map(|i| i.0 as usize).collect();
        sheets.sort_unstable();
        sheets.dedup();
        sheets_of.insert(net, sheets);
    }
    sheets_of
}
