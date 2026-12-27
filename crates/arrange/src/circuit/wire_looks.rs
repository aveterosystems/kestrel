//! How somebody made wires look, which the new wires of the same nets take over.

use std::collections::HashMap;

use ecad_edit::schematic::{Command, Setting, SheetItem};
use ecad_model::*;
use ecad_nets::{Item, Nets, Page};

type Look = (Nm, LineStyle, Option<[u8; 4]>);

/// By the name of the net, the look that most of its wires have, where it isn't the usual one.
pub(crate) struct WireLooks(HashMap<String, Look>);

impl WireLooks {
    pub fn of(page: &Page, nets: &Nets) -> Self {
        let mut count: Vec<(String, Look, usize)> = Vec::new();
        for (n, wire) in wires(page) {
            let Some(net) = nets.net(page.instance, Item::Wire(n)).map(|net| nets.name(net)) else {
                continue;
            };
            match count.iter_mut().find(|one| one.0 == net && one.1 == look(wire)) {
                Some(one) => one.2 += 1,
                None => count.push((net.to_owned(), look(wire), 1)),
            }
        }
        count.sort_by_key(|one| one.2);
        let mut of: HashMap<String, Look> = count.into_iter().map(|(net, look, _)| (net, look)).collect();
        of.retain(|_, look| *look != USUAL);
        Self(of)
    }

    /// Gives the wires on a sheet the looks of their nets, but for those that `stayed`.
    pub fn commands(&self, page: &Page, nets: &Nets, sheet: u32, stayed: &[Wire]) -> Vec<Command> {
        let mut all: Vec<(Look, Vec<SheetItem>)> = Vec::new();
        let has_stayed = |wire: &Wire| stayed.iter().any(|old| (old.start, old.end) == (wire.start, wire.end));
        let is_new = |wire: &Wire| look(wire) == USUAL && !has_stayed(wire);
        for (n, _) in wires(page).filter(|(_, wire)| !self.0.is_empty() && is_new(wire)) {
            let item = Item::Wire(n);
            let net = nets.net(page.instance, item).map(|net| nets.name(net));
            let Some(look) = net.and_then(|net| self.0.get(net)) else {
                continue;
            };
            let item = SheetItem { sheet, item };
            match all.iter_mut().find(|one| one.0 == *look) {
                Some(one) => one.1.push(item),
                None => all.push((*look, vec![item])),
            }
        }
        let command = |((width, style, colour), items)| Command::Set {
            items,
            to: Setting::Line { width, style, colour },
        };
        all.into_iter().map(command).collect()
    }
}

const USUAL: Look = (0, LineStyle::Solid, None);

fn look(wire: &Wire) -> Look {
    (wire.width, wire.style, wire.colour)
}

fn wires<'a>(page: &Page<'a>) -> impl Iterator<Item = (u32, &'a Wire)> {
    let wires = (0..).zip(page.sheet().wires.iter());
    wires.filter(|(_, wire)| wire.kind == WireKind::Wire)
}
