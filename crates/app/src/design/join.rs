//! A board made up for a schematic that has none, so that its parts and nets can be listed.

use std::{collections::HashMap, sync::Arc};

use ecad_model::{
    Board, Footprint, FootprintFlags, LayerSet, Net, NetId, Pad, PadKind, PadShape, Placement, Point, Property,
    Schematic, Side, Symbol, WireKind,
};
use ecad_nets::{Item, Nets, Page, pins, property, stacked};

/// Adds the nets that the board does not have yet, and the parts as well if there is no board.
pub(crate) fn joined(mut board: Board, schematic: &Schematic, nets: &Nets) -> Board {
    let all = Arc::make_mut(&mut board.nets);
    if all.is_empty() {
        all.push(Net::default());
    }
    let mut known: HashMap<Arc<str>, NetId> = (0..).map(NetId).zip(&*all).map(|(i, n)| (n.name.clone(), i)).collect();
    for n in nets
        .all()
        .filter(|n| !nets.name(*n).is_empty() && !is_bus(schematic, nets, *n))
    {
        let name: Arc<str> = nets.name(n).into();
        known.entry(name.clone()).or_insert_with(|| {
            all.push(Net { name, class: 0 });
            NetId(all.len() as u32 - 1)
        });
    }
    if !board.is_drawn() {
        let mut parts: Vec<Footprint> = vec![];
        let mut at: HashMap<&str, usize> = HashMap::new();
        for page in (0..schematic.instances.len()).filter_map(|i| Page::new(schematic, i)) {
            for (i, y) in (0..).zip(page.sheet().symbols.iter()) {
                let name = page.reference(y);
                if name.starts_with('#') {
                    continue;
                }
                let k = *at.entry(name).or_insert_with(|| {
                    parts.push(part(name, y));
                    parts.len() - 1
                });
                for (k2, pin) in (0..).zip(pins(page.sheet(), y, page.unit(y))) {
                    let net = nets.net(page.instance, Item::Pin(i, k2)).map(|n| nets.name(n));
                    let net = net.and_then(|n| known.get(n)).copied().unwrap_or(NetId::NONE);
                    let numbers = stacked(&pin.number).unwrap_or_else(|| vec![pin.number.to_string()]);
                    parts[k].pads.extend(numbers.iter().map(|n| pad(n, &pin.name, net)));
                }
            }
        }
        board.footprints = Arc::new(parts.into_iter().map(Arc::new).collect());
    }
    board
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
        side: Side::Top,
        locked: false,
        properties: vec![property("Reference", reference), property("Value", text("Value"))],
        description: Some(text("Description").into()),
        path: None,
        flags: FootprintFlags {
            not_in_bom: !symbol.in_bom,
            do_not_fit: symbol.do_not_fit,
            ..Default::default()
        },
        pads: vec![],
        shapes: vec![],
        texts: vec![],
        zones: vec![],
        models: vec![],
        net_ties: vec![],
        clearance: None,
        template: None,
        src: None,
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
        offset: Point::ZERO,
        drill: None,
        layers: LayerSet::default(),
        net,
        function: Some(name.clone()),
        mask_margin: None,
        paste_margin: None,
        paste_ratio: None,
        clearance: None,
        src: None,
    }
}
