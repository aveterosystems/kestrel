//! Where a net on the sheet can be joined.

use std::collections::BTreeSet;

use ecad_model::*;
use ecad_nets::{Item, Nets, Page};

use crate::circuit::{Circuit, Island};
use crate::plain::best_way;
use crate::squares::Way;
use crate::symbols::{Body, Mark, Says};

/// What touches on the sheet, by its places.
#[derive(Clone, Debug, Default)]
pub(crate) struct Anchors {
    /// Pins of parts and of child sheets, and which way a wire leads away.
    pub pins: Vec<(Point, Way)>,
    pub wires: Vec<(Point, Point)>,
}

impl Anchors {
    /// The places of an island, without those of symbols that are drawn again.
    pub fn of(page: &Page, nets: &Nets, island: &Island, again: &[usize]) -> Self {
        let sheet = page.sheet();
        let mut anchors = Self::default();
        let groups = island.groups.iter().map(|&n| &nets.groups()[n]);
        for item in groups.flat_map(|group| &group.items) {
            match *item {
                Item::Pin(n, k) if !again.contains(&(n as usize)) => {
                    let symbol = &sheet.symbols[n as usize];
                    let Some(def) = symbol.def.and_then(|d| sheet.library.get(d)) else {
                        continue;
                    };
                    let body = Body::of(symbol, def, page.unit(symbol));
                    // The symbol of a supply is no place to go on from.
                    if !def.power
                        && let Some(pin) = body.pins.get(k as usize)
                    {
                        anchors.pins.push((pin.at, pin.way));
                    }
                }
                Item::SheetPin(n, k) => {
                    let child = &sheet.children[n as usize];
                    let at = child.pins[k as usize].at;
                    let middle = child.at + Point::new(child.size.0 / 2, child.size.1 / 2);
                    let level = at.x == child.at.x || at.x == child.at.x + child.size.0;
                    let out = if level {
                        Point::new(at.x - middle.x, 0)
                    } else {
                        Point::new(0, at.y - middle.y)
                    };
                    anchors.pins.push((at, Way::towards(out)));
                }
                Item::Wire(n) => {
                    let wire = &sheet.wires[n as usize];
                    anchors.wires.push((wire.start, wire.end));
                }
                _ => {}
            }
        }
        anchors
    }
}

/// A flag on everything on the sheet that needs the name of its net and has none, but for the nets in `done`.
pub(crate) fn flags(circuit: &Circuit, page: &Page, nets: &Nets, again: &[usize], done: &BTreeSet<usize>) -> Vec<Mark> {
    let mut marks = Vec::new();
    for (net, one) in circuit.nets.iter().enumerate().filter(|(net, _)| !done.contains(net)) {
        for island in one.islands.iter().filter(|island| !island.has_name) {
            let anchors = Anchors::of(page, nets, island, again);
            let pin = anchors.pins.first().copied();
            let place = pin.or_else(|| anchors.wires.first().map(|wire| (wire.0, Way::Up)));
            marks.extend(place.map(|(at, way)| Mark {
                net,
                at,
                way: best_way(&one.flag, way),
                says: Says::Name,
            }));
        }
    }
    marks
}
