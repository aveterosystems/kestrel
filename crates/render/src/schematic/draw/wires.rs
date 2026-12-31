//! Wires, buses, and what stands on them.

use ecad_model::*;
use ecad_nets::{Item, Page};

use super::is_bus;
use crate::{
    geometry::{self, Solid},
    schematic::hops,
    schematic::net_signs::is_own,
    schematic::painter::{FADED, LINE, Level, MIL, PEN, Painter, Shade, WIRE, own},
};

/// How much wider than a wire the colour of its net is behind it. With the usual wires that leaves gaps between those a
/// tenth of an inch apart.
const BAND: Nm = 34 * MIL;

/// How wide a wire or bus is drawn.
pub fn wire_width(w: &Wire) -> Nm {
    match w.kind {
        _ if w.width > 0 => w.width,
        WireKind::Wire => PEN,
        WireKind::Bus => 2 * PEN,
    }
}

/// The same in the colour of its net. Those that bring power are stronger.
fn width_on_net(w: &Wire, of_net: Option<u32>) -> Nm {
    let brings_power = of_net.is_some_and(|colour| !is_own(colour));
    wire_width(w) * if brings_power { 3 } else { 2 } / 2
}

/// The colour of a net, or of a pin that is plotted, as a band behind its line, so that it is seen from afar and the line stays clear.
pub(super) fn band(p: &mut Painter, item: Item, path: &[ShapeKind], width: Nm) {
    if let Some(colour) = p.signs.colours.get(&item).copied().filter(|&colour| is_own(colour)) {
        let solids = solids(path, width + BAND, LineStyle::Solid);
        p.add(Level::Band, WIRE, colour | FADED, 0, &solids);
    }
}

/// The pieces of a wire as they are drawn. An arc is too short for dashes.
fn solids(path: &[ShapeKind], width: Nm, style: LineStyle) -> Vec<Solid> {
    let mut solids = vec![];
    for piece in path {
        let is_arc = matches!(piece, ShapeKind::Arc(_));
        let shape = Shape {
            kind: piece.clone(),
            width,
            style: if is_arc { LineStyle::Solid } else { style },
            fill: Fill::None,
            layer: LayerId(0),
            net: NetId::NONE,
            src: None,
        };
        geometry::shape(&shape, &Placement::default(), &mut solids);
    }
    solids
}

/// The colour of a wire or a bus: its own from the file, or else that of its net.
pub fn wire_colour(w: &Wire, of_net: Option<u32>) -> u32 {
    let usual = if w.kind == WireKind::Bus {
        Shade::Bus
    } else {
        Shade::Wire
    };
    w.colour.map(|c| own(c, false)).or(of_net).unwrap_or(usual as u32)
}

/// A wire or a bus.
pub fn wire(p: &mut Painter, page: &Page, i: u32) {
    let w = &page.sheet().wires[i as usize];
    let path = hops::path(page.sheet(), page.schematic.wire_hops, w);
    let of_net = p.signs.colours.get(&Item::Wire(i)).copied();
    let colour = wire_colour(w, of_net);
    let width = width_on_net(w, of_net);
    band(p, Item::Wire(i), &path, width);
    p.add(Level::Line, WIRE, colour, 0, &solids(&path, width, w.style));
    let hit = Solid::Line {
        a: w.start,
        b: w.end,
        r: width as f64 / 2.0,
    };
    p.hit(Item::Wire(i), hit);
}

/// The short slanted line from a bus to a wire.
pub fn bus_entry(p: &mut Painter, (a, b): (Point, Point), i: u32) {
    let colour = p.wire_colour(Item::BusEntry(i), Shade::Wire);
    band(p, Item::BusEntry(i), &[ShapeKind::Line { start: a, end: b }], PEN);
    p.strokes(WIRE, colour, PEN, &[a, b]);
    p.hit(Item::BusEntry(i), Solid::Line { a, b, r: 0.0 });
}

/// The dot where wires join.
pub fn dot(j: &Junction) -> Solid {
    let d = if j.diameter > 0 { j.diameter } else { 36 * MIL };
    Solid::disc(j.at, d as f64 / 2.0)
}

/// The dot where wires join.
pub fn junction(p: &mut Painter, page: &Page, j: &Junction, i: u32) {
    let dot = dot(j);
    let on_bus = is_bus(page, Item::Junction(i));
    let usual = if on_bus { Shade::Bus } else { Shade::Wire };
    let colour = p.wire_colour(Item::Junction(i), usual);
    p.add(Level::Dot, WIRE, colour, 0, std::slice::from_ref(&dot));
    p.hit(Item::Junction(i), dot);
}

/// The cross that says a pin is meant to stay open.
pub fn no_connect(p: &mut Painter, at: Point, i: u32) {
    let r = 24 * MIL;
    let ends = [(1, 1), (1, -1)].map(|(x, y)| Point::new(x * r, y * r));
    for d in ends {
        p.strokes(LINE, Shade::Quiet as u32, PEN, &[at - d, at + d]);
    }
    p.hit(Item::NoConnect(i), Solid::upright(&Rect::around([at]).grown(r)));
}
