//! What is on the sheet already, as a block that is never moved, so that new wires can go to it and around it.

use std::collections::{BTreeSet, HashMap};

use ecad_model::*;
use ecad_nets::{Item, Page};

use super::blocks::{Block, Joint, Variant};
use crate::anchors::Anchors;
use crate::circuit::{NetKind, Reading};
use crate::layout::{frame, shapes, solid};
use crate::squares::{Area, Cell, Way};
use crate::symbols::Body;

/// The supplies in `anywhere` can be joined wherever they are.
pub(super) fn standing(reading: &Reading, page: &Page, anywhere: &BTreeSet<usize>) -> Block {
    let size = ecad_nets::paper(&page.sheet().title.paper);
    let (inside, title) = frame(size);
    // Wires may go right along the frame, so that they get out of a pin beside it.
    let inside = inside.grown(1);
    let mut variant = Variant {
        solid: solid(page, reading)
            .into_iter()
            .chain(shapes(page))
            .map(Area::under)
            .collect(),
        area: Some(inside),
        ..Variant::default()
    };
    variant.solid.push(title);
    variant.solid.extend(around(inside, paper(size)));
    add_wires(&mut variant, reading, page);
    add_joints(&mut variant, reading, page, anywhere);
    Block::standing(variant)
}

/// How many squares the paper has.
pub(super) fn paper((w, h): (Nm, Nm)) -> Cell {
    Cell::near(Point::new(w, h)) + Cell::new(1, 1)
}

/// The four edges of the paper outside its frame.
fn around(inside: Area, size: Cell) -> [Area; 4] {
    let area = |x, y, to_x, to_y| Area {
        min: Cell::new(x, y),
        max: Cell::new(to_x, to_y),
    };
    [
        area(0, 0, size.x, inside.min.y - 1),
        area(0, inside.max.y + 1, size.x, size.y),
        area(0, 0, inside.min.x - 1, size.y),
        area(inside.max.x + 1, 0, size.x, size.y),
    ]
}

/// Every wire on the grid, with its net, or a number of its own if the net is none of the drawing. The others are
/// only in the way.
fn add_wires(variant: &mut Variant, reading: &Reading, page: &Page) {
    let nets = &reading.circuit.nets;
    let mut net_of: HashMap<usize, usize> = HashMap::new();
    for (net, one) in nets.iter().enumerate() {
        let groups = one.islands.iter().flat_map(|island| &island.groups);
        net_of.extend(groups.map(|&group| (group, net)));
    }
    for (n, group) in reading.nets.groups().iter().enumerate() {
        if group.instance as usize != reading.instance {
            continue;
        }
        let net = net_of.get(&n).copied().unwrap_or(nets.len() + n);
        for item in &group.items {
            let Item::Wire(wire) = *item else { continue };
            let wire = &page.sheet().wires[wire as usize];
            match (Cell::at(wire.start), Cell::at(wire.end)) {
                (Some(a), Some(b)) if a.x == b.x || a.y == b.y => variant.wires.push((net, vec![a, b])),
                _ => variant.solid.push(Area::under(Rect::around([wire.start, wire.end]))),
            }
        }
    }
}

/// How far from the place where a supply begins it can be joined, in steps.
const AT_ITS_BEGINNING: i32 = 30;

/// Where each net can be joined: a signal wherever it is, but a supply only near where it begins, as elsewhere its
/// symbol is just as good.
fn add_joints(variant: &mut Variant, reading: &Reading, page: &Page, anywhere: &BTreeSet<usize>) {
    let mut join = |net: usize, at: Point, way: Way, is_pin: bool, is_named: bool| {
        let Some(cell) = Cell::at(at) else { return };
        let places = vec![(cell, way)];
        variant.joints.push(Joint { net, places });
        variant.pins.extend(is_pin.then_some((cell, way, net)));
        variant.names.extend(is_named.then_some(cell));
    };
    for (net, one) in reading.circuit.nets.iter().enumerate() {
        for island in &one.islands {
            let group = island.groups.first().map(|&group| &reading.nets.groups()[group]);
            let beginning = group.and_then(|group| reading.beginnings.get(&group.net));
            let beginning = beginning.and_then(|&(symbol, pin)| pin_at(page, symbol, pin));
            let is_near = |at: Point| {
                one.kind == NetKind::Signal
                    || anywhere.contains(&net)
                    || beginning.is_some_and(|from| Cell::near(from).steps_to(Cell::near(at)) <= AT_ITS_BEGINNING)
            };
            let anchors = Anchors::of(page, &reading.nets, island, &reading.loose.chosen);
            for &(at, way) in anchors.pins.iter().filter(|pin| is_near(pin.0)) {
                join(net, at, way, true, island.has_name);
            }
            for &(at, _) in anchors.wires.iter().filter(|wire| is_near(wire.0)) {
                join(net, at, Way::Up, false, island.has_name);
            }
        }
    }
}

fn pin_at(page: &Page, symbol: usize, pin: usize) -> Option<Point> {
    let symbol = &page.sheet().symbols[symbol];
    let def = page.sheet().library.get(symbol.def?)?;
    let body = Body::of(symbol, def, page.unit(symbol));
    body.pins.get(pin).map(|pin| pin.at)
}
