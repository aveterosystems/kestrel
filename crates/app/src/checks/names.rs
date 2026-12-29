//! What things on a board and on a sheet are called in a list of findings.

use ecad_check::erc;
use ecad_model::{LayerId, LayerKind, NetId};
use ecad_nets::Item as Drawn;
use ecad_rules::{Item, ItemId};

use crate::{
    design::{Design, names::net_marked},
    drawings::schematic::thing_name,
};

/// Everything a finding on the board is about.
pub(super) fn on_board(design: &Design, items: &[ItemId]) -> Vec<String> {
    let found = items.iter().filter_map(|id| id.find(&design.board));
    found.map(|item| board_item(design, item)).collect()
}

/// Everything a finding on the schematic is about.
pub(super) fn on_sheets(design: &Design, spots: &[erc::Spot]) -> Vec<String> {
    spots.iter().filter_map(|&spot| sheet_item(design, spot)).collect()
}

/// What a thing on the board is called, with its net.
pub(crate) fn board_item(design: &Design, item: Item) -> String {
    let net = |net: NetId| match design.board.nets.get(net.0 as usize) {
        Some(found) if net != NetId::NONE => net_marked(&found.name),
        _ => "no net".to_owned(),
    };
    match item {
        Item::Track(track) => format!("Track, {}", net(track.net)),
        Item::Via(via) => format!("Via, {}", net(via.net)),
        Item::ViaHole(via) => format!("Hole of a via, {}", net(via.net)),
        Item::Pad(footprint, pad) | Item::PadHole(footprint, pad) => {
            let part = footprint.reference();
            match (&*pad.number, pad.net) {
                ("", NetId::NONE) => format!("{part} hole"),
                (number, NetId::NONE) => format!("{part} pin {number}"),
                (number, on) => format!("{part} pin {number}, {}", net(on)),
            }
        }
        Item::Zone(zone, _) if zone.keepout.is_some() => named("Rule area", zone.name.as_deref()),
        Item::Zone(zone, _) => format!("Area, {}", net(zone.net)),
        Item::Shape(shape, footprint) => {
            let name = shape_name(design, shape.layer);
            footprint.map_or(name.clone(), |f| format!("{} {}", f.reference(), lower(&name)))
        }
        Item::Text(text, footprint) => {
            let name = format!(
                "“{}”",
                text.text
                    .replace("${REFERENCE}", footprint.map_or("", |f| f.reference()))
            );
            footprint.map_or(format!("Text {name}"), |f| format!("{} text {name}", f.reference()))
        }
        Item::Footprint(footprint) => match footprint.reference() {
            "" => "Part without a name".to_owned(),
            name => name.to_owned(),
        },
    }
}

fn shape_name(design: &Design, layer: LayerId) -> String {
    let layer = design.board.layers.get(layer.0 as usize);
    match layer.map(|l| l.kind) {
        Some(LayerKind::Edge) => "Edge of the board".to_owned(),
        Some(LayerKind::Silk) => "Silkscreen".to_owned(),
        Some(LayerKind::Copper(_)) => "Copper drawing".to_owned(),
        _ => layer.map_or("Drawing".to_owned(), |l| format!("Drawing on {}", l.name)),
    }
}

fn lower(name: &str) -> String {
    let mut letters = name.chars();
    letters
        .next()
        .map_or(String::new(), |first| first.to_lowercase().chain(letters).collect())
}

fn named(what: &str, name: Option<&str>) -> String {
    name.filter(|n| !n.is_empty())
        .map_or(what.to_owned(), |name| format!("{what} {name}"))
}

fn sheet_item(design: &Design, (sheet, item): erc::Spot) -> Option<String> {
    let (name, _) = thing_name(design, sheet as usize, item)?;
    let what = match item {
        Drawn::Symbol(_) | Drawn::Field(..) | Drawn::Pin(..) => return Some(name),
        Drawn::NoConnect(_) => return Some("No-connect mark".to_owned()),
        Drawn::Text(_) => return Some("Text".to_owned()),
        Drawn::Shape(_) => return Some("Drawing".to_owned()),
        Drawn::Picture(_) => return Some("Picture".to_owned()),
        Drawn::Table(_) | Drawn::Cell(..) => return Some("Table".to_owned()),
        Drawn::Wire(_) => "Wire",
        Drawn::Junction(_) => "Junction",
        Drawn::BusEntry(_) => "Bus entry",
        Drawn::Label(_) => "Label",
        Drawn::Sheet(_) => "Sheet",
        Drawn::SheetPin(..) => "Sheet pin",
    };
    Some(if name == "No net name" {
        what.to_owned()
    } else {
        format!("{what} {name}")
    })
}
