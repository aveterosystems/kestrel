//! Which nets supply something, so that they stand together in the list.

use std::collections::HashSet;

use ecad_model::NetId;
use ecad_nets::property;
use ecad_parts::Family;

use crate::{
    design::{Design, names::net_short},
    simulate::is_ground,
};

/// The grounds, the nets that power symbols name, and those of `likely` with a capacitor to ground. A voltage in its
/// name does not make a net a supply: `5V_FB` and `SDA_1V8` have one too.
pub(super) fn supplies(design: &Design, likely: impl Iterator<Item = NetId>) -> HashSet<NetId> {
    let name = |net: NetId| design.board.nets.get(net.0 as usize).map_or("", |n| &*n.name);
    let symbols = named_by_symbols(design);
    let filtered = with_capacitors(design);
    let listed = design.facts.net_list.iter().copied();
    let by_name = listed.filter(|&net| is_ground(name(net)) || symbols.contains(&*net_short(name(net))));
    by_name.chain(likely.filter(|net| filtered.contains(net))).collect()
}

/// What the power symbols of the schematic call their nets.
fn named_by_symbols(design: &Design) -> HashSet<&str> {
    let sheets = design.schematic.sheets.iter();
    let symbols = sheets.flat_map(|sheet| sheet.symbols.iter().map(move |symbol| (sheet, symbol)));
    let power = symbols.filter(|(sheet, symbol)| {
        symbol
            .def
            .and_then(|def| sheet.library.get(def))
            .is_some_and(|def| def.power)
    });
    power
        .filter_map(|(_, symbol)| property(&symbol.properties, "Value"))
        .collect()
}

/// The nets with a capacitor between them and a ground.
fn with_capacitors(design: &Design) -> HashSet<NetId> {
    let board = &design.board;
    let is_ground = |net: &NetId| board.nets.get(net.0 as usize).is_some_and(|n| is_ground(&n.name));
    let mut found = HashSet::new();
    for part in board.footprints.iter() {
        if Family::of(part.reference()) != Family::Capacitors {
            continue;
        }
        let nets = || part.pads.iter().map(|pad| pad.net).filter(|net| *net != NetId::NONE);
        if nets().any(|net| is_ground(&net)) {
            found.extend(nets());
        }
    }
    found
}
