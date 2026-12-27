//! Capacitors between the same two nets, drawn as a row between two rails. So they are drawn in data sheets, as they
//! all do the same work and none of them has a place of its own in the circuit.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::single::drawings;
use super::{Block, Joint, Variant, to_ground};
use crate::circuit::Circuit;
use crate::squares::{Area, Cell, Way};
use crate::symbols::Outline;

/// More than this many are split into several rows, so that a row stays narrower than a page.
const LONGEST: usize = 8;

/// Sets of two and more capacitors in parallel.
pub(super) fn find(circuit: &Circuit, is_taken: &[bool]) -> Vec<Vec<usize>> {
    let mut sets: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    for (n, piece) in circuit.pieces.iter().enumerate().filter(|(n, _)| !is_taken[*n]) {
        if let Some(nets) = to_ground(circuit, piece) {
            sets.entry((piece.group.clone(), piece.section, nets))
                .or_default()
                .push(n);
        }
    }
    let sets = sets.into_values().filter(|set| set.len() > 1);
    let split = |set: Vec<usize>| {
        let rows = set.len().div_ceil(LONGEST);
        set.chunks(set.len().div_ceil(rows))
            .map(<[_]>::to_vec)
            .collect::<Vec<_>>()
    };
    sets.flat_map(split).collect()
}

pub(super) fn block(circuit: &Circuit, pieces: Vec<usize>) -> Block {
    let mut variant = Variant::default();
    let (mut tops, mut bottoms, mut nets) = (Vec::new(), Vec::new(), (0, 0));
    let mut right = 0;
    for &n in &pieces {
        let Some((outline, top, bottom)) = upright(circuit, n) else {
            continue;
        };
        nets = to_ground(circuit, &circuit.pieces[n]).unwrap_or(nets);
        let area = Area::around(outline.solid.iter().flat_map(|area| [area.min, area.max]));
        let at = Cell::new(right - area.min.x, -top.y);
        right += area.size().x + 1;
        variant.add(circuit, n, at, &outline);
        tops.push(top + at);
        bottoms.push(bottom + at);
    }
    variant.close(&tops);
    variant.close(&bottoms);
    rail(&mut variant, nets.0, &tops, Way::Up);
    rail(&mut variant, nets.1, &bottoms, Way::Down);
    Block::new(circuit, pieces, vec![variant])
}

/// A capacitor with its ground below and its texts on the right, and its two pins.
pub(super) fn upright(circuit: &Circuit, n: usize) -> Option<(Arc<Outline>, Cell, Cell)> {
    let piece = &circuit.pieces[n];
    let (top, _) = to_ground(circuit, piece)?;
    let first = usize::from(piece.pins[0].net != Some(top));
    drawings(piece).into_iter().find_map(|(outline, _)| {
        let (up, down) = (outline.pins[first], outline.pins[1 - first]);
        let is_it = up.way == Way::Up && down.way == Way::Down;
        let (up, down) = (up.cell?, down.cell?);
        is_it.then_some((outline, up, down))
    })
}

/// A wire along pins, one step away from them.
fn rail(variant: &mut Variant, net: usize, pins: &[Cell], way: Way) {
    let far = pins.iter().map(|pin| pin.step(way, 1).y);
    let y = if way == Way::Up { far.min() } else { far.max() };
    let (Some(y), Some(first), Some(last)) = (y, pins.first(), pins.last()) else {
        return;
    };
    let (start, end) = (Cell::new(first.x, y), Cell::new(last.x, y));
    variant
        .wires
        .extend(pins.iter().map(|pin| (net, vec![*pin, Cell::new(pin.x, y)])));
    variant.wires.push((net, vec![start, end]));
    let places = vec![(start, Way::Left), (end, Way::Right), (start, way), (end, way)];
    variant.joints.push(Joint { net, places });
}
