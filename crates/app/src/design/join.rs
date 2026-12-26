//! The nets of a schematic on its board, and a board made up for a schematic that has none, so that its parts and nets
//! can be listed.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use ecad_edit::History;
use ecad_model::{
    Board, Footprint, FootprintFlags, LayerSet, Net, NetClass, NetId, Pad, PadKind, PadShape, Placement, Point,
    Property, Schematic, Symbol, WireKind,
};
use ecad_nets::{Item, Nets, Page, pins, property, stacked};

use crate::design::Design;

/// The nets of the schematic that the board does not have yet, with their classes.
pub(crate) fn missing_nets(
    board: &Board,
    schematic: &Schematic,
    nets: &Nets,
    class_of: &mut dyn FnMut(&str) -> NetClass,
) -> Vec<(Arc<str>, NetClass)> {
    let mut known: HashSet<Arc<str>> = board.nets.iter().map(|net| net.name.clone()).collect();
    let drawn = nets.all().filter(|n| !is_bus(schematic, nets, *n));
    let names = drawn.map(|n| Arc::<str>::from(nets.name(n))).filter(|n| !n.is_empty());
    names
        .filter(|name| known.insert(name.clone()))
        .map(|name| (name.clone(), class_of(&name)))
        .collect()
}

/// The board with the nets of the schematic that it does not have yet.
pub(crate) fn with_nets(
    board: Board,
    schematic: &Schematic,
    nets: &Nets,
    class_of: &mut dyn FnMut(&str) -> NetClass,
) -> Board {
    let missing = missing_nets(&board, schematic, nets, class_of);
    let mut board = board;
    if board.nets.is_empty() {
        // The one that stands for none.
        board.nets = Arc::new(vec![Net::default()]);
    }
    let mut history = History::new(board);
    history.add_nets(missing);
    history.board().clone()
}

/// The same, with the parts as well if there is no board.
pub(crate) fn joined(
    board: Board,
    schematic: &Schematic,
    nets: &Nets,
    class_of: &mut dyn FnMut(&str) -> NetClass,
) -> Board {
    let mut board = with_nets(board, schematic, nets, class_of);
    if !board.is_drawn() {
        let known: HashMap<Arc<str>, NetId> = (0..)
            .map(NetId)
            .zip(&*board.nets)
            .map(|(i, n)| (n.name.clone(), i))
            .collect();
        let mut parts: Vec<Footprint> = vec![];
        let mut at: HashMap<&str, usize> = HashMap::new();
        let mut varied = HashMap::new();
        for (path, page) in schematic
            .instances
            .iter()
            .zip(0..)
            .filter_map(|(u, i)| Some((&u.path, Page::new(schematic, i)?)))
        {
            for (i, y) in (0..).zip(page.sheet().symbols.iter()) {
                let name = page.reference(y);
                if name.starts_with('#') {
                    continue;
                }
                let k = *at.entry(name).or_insert_with(|| {
                    parts.push(part(name, y));
                    parts.len() - 1
                });
                // The made up part goes by the uuid of its symbol, so a sheet used twice gives the variants of its first use.
                let own = y
                    .instances
                    .iter()
                    .find(|u| u.path == *path)
                    .filter(|u| !u.variants.is_empty());
                if let Some(own) = own {
                    varied.entry(y.uuid.clone()).or_insert_with(|| own.variants.clone());
                }
                parts[k]
                    .pads
                    .extend(symbol_pads(&page, i, nets, |net| known.get(nets.name(net)).copied()));
            }
        }
        board.footprints = Arc::new(parts.into_iter().map(Arc::new).collect());
        board.variants.parts = Arc::new(varied);
    }
    board
}

/// The pins of a part as the schematic has them now, which the board may not have yet.
pub(crate) fn drawn_pads(design: &Design, reference: &str) -> Vec<Pad> {
    let uses = design.facts.symbols.get(reference).into_iter().flatten();
    let known = |net: ecad_nets::Net| design.facts.net_of.get(net.0 as usize).copied();
    uses.filter_map(|&(at, symbol)| Some((Page::new(&design.schematic, at)?, symbol)))
        .flat_map(|(page, symbol)| symbol_pads(&page, symbol, &design.nets, known))
        .collect()
}

/// A pad for each pin of a symbol on a sheet, on the net that `known` says the board has for it.
fn symbol_pads(page: &Page, at: u32, nets: &Nets, known: impl Fn(ecad_nets::Net) -> Option<NetId>) -> Vec<Pad> {
    let Some(symbol) = page.sheet().symbols.get(at as usize) else {
        return vec![];
    };
    let mut pads = vec![];
    for (k, pin) in (0..).zip(pins(page.sheet(), symbol, page.unit(symbol))) {
        let net = nets.net(page.instance, Item::Pin(at, k));
        let net = net.and_then(&known).unwrap_or(NetId::NONE);
        let numbers = stacked(&pin.number).unwrap_or_else(|| vec![pin.number.to_string()]);
        pads.extend(numbers.iter().map(|n| pad(n, &pin.name, net)));
    }
    pads
}

fn is_bus(schematic: &Schematic, nets: &Nets, n: ecad_nets::Net) -> bool {
    let bus = |&(at, item): &(u32, Item)| {
        let Item::Wire(i) = item else { return false };
        let sheet = schematic
            .instances
            .get(at as usize)
            .and_then(|p| schematic.sheets.get(p.sheet));
        sheet
            .and_then(|s| s.wires.get(i as usize))
            .is_some_and(|w| w.kind == WireKind::Bus)
    };
    !nets.members(n).is_empty() || nets.items(n).iter().any(bus)
}

/// A part known only from its symbol, without a place on a board.
fn part(reference: &str, symbol: &Symbol) -> Footprint {
    let text = |name| property(&symbol.properties, name).unwrap_or("");
    let property = |name: &str, value: &str| Property {
        name: name.into(),
        value: value.into(),
        text: None,
    };
    Footprint {
        library: text("Footprint").into(),
        uuid: symbol.uuid.clone(),
        place: Placement {
            at: Point::ZERO,
            angle: 0.,
        },
        properties: vec![property("Reference", reference), property("Value", text("Value"))],
        description: Some(text("Description").into()),
        flags: FootprintFlags {
            not_in_bom: !symbol.in_bom,
            do_not_fit: symbol.do_not_fit,
            ..Default::default()
        },
        ..Footprint::default()
    }
}

fn pad(number: &str, name: &Arc<str>, net: NetId) -> Pad {
    Pad {
        number: number.into(),
        kind: PadKind::Smd,
        shape: PadShape::Rect,
        at: Point::ZERO,
        angle: 0.,
        size: (0, 0),
        layers: LayerSet::default(),
        net,
        function: Some(name.clone()),
        ..Pad::default()
    }
}
