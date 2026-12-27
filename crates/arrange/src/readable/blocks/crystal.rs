//! A crystal with its two load capacitors: the crystal lies, and a capacitor hangs from each of its ends. This is how
//! the makers of controllers draw it in their application notes, such as ST's AN2867.

use std::sync::Arc;

use super::rows::upright;
use super::single::drawings;
use super::{Block, Joint, Variant, to_ground};
use crate::circuit::{Circuit, NetKind, Piece};
use crate::squares::{Area, Cell, Way};
use crate::symbols::Outline;

/// The nets at the two ends of a crystal. Its case may have pins of its own.
fn ends(circuit: &Circuit, piece: &Piece) -> Option<(usize, usize)> {
    let is_crystal = ["Crystal", "Resonator"].iter().any(|name| piece.id.contains(name));
    let nets = piece.pins.iter().filter_map(|pin| pin.net);
    let mut nets: Vec<usize> = nets.filter(|&net| circuit.nets[net].kind == NetKind::Signal).collect();
    nets.sort_unstable();
    match nets[..] {
        [a, b] if is_crystal && a != b => Some((a, b)),
        _ => None,
    }
}

/// Each crystal with one capacitor to ground at each end.
pub(super) fn find(circuit: &Circuit) -> Vec<Vec<usize>> {
    let pieces = circuit.pieces.iter().enumerate();
    let find = |(n, crystal): (usize, &Piece)| {
        let (a, b) = ends(circuit, crystal)?;
        let at = |net: usize| {
            let on = |piece: &Piece| to_ground(circuit, piece).is_some_and(|nets| nets.0 == net);
            let pieces = circuit.pieces.iter().enumerate();
            let mut found = pieces.filter(|(_, piece)| on(piece) && piece.group == crystal.group);
            found.next().filter(|_| found.next().is_none()).map(|found| found.0)
        };
        Some(vec![n, at(a)?, at(b)?])
    };
    pieces.filter_map(find).collect()
}

pub(super) fn block(circuit: &Circuit, pieces: Vec<usize>) -> Block {
    let mut variants = Vec::new();
    for (outline, cost) in drawings(&circuit.pieces[pieces[0]]) {
        // Its texts go above, as the capacitors are below.
        if let Some(variant) = hang(circuit, &pieces, &outline) {
            variants.push(Variant { cost, ..variant });
        }
    }
    if variants.is_empty() {
        // It's drawn otherwise in its library, so the three only stay side by side.
        let mut row = Variant::default();
        let mut right = 0;
        for &n in &pieces {
            let (outline, _) = drawings(&circuit.pieces[n]).swap_remove(0);
            row.add(circuit, n, Cell::new(right - outline.area().min.x, 0), &outline);
            right += outline.area().size().x + 6;
        }
        variants.push(row);
    }
    Block::new(circuit, pieces, variants)
}

fn hang(circuit: &Circuit, pieces: &[usize], crystal: &Arc<Outline>) -> Option<Variant> {
    let capacitors = [upright(circuit, pieces[1])?, upright(circuit, pieces[2])?];
    let mut variant = Variant::default();
    variant.add(circuit, pieces[0], Cell::default(), crystal);
    let end = |way: Way| {
        let pins = std::iter::zip(&circuit.pieces[pieces[0]].pins, &crystal.pins);
        pins.filter_map(|(pin, at)| Some((pin.net?, at.cell?, at.way)))
            .find(|pin| pin.2 == way)
    };
    let (left, right) = (end(Way::Left)?, end(Way::Right)?);
    let net_of = |n: usize| to_ground(circuit, &circuit.pieces[pieces[n + 1]]);
    let first = usize::from(net_of(0)?.0 != left.0);
    let ground = net_of(0)?.1;
    let mut bottoms = Vec::new();
    for (n, (net, pin, way)) in [(first, left), (1 - first, right)] {
        let (outline, top, bottom) = &capacitors[n];
        let at = room_beside(&variant.solid, outline, *top, pin, way)?;
        variant.add(circuit, pieces[n + 1], at, outline);
        let corner = Cell::new((at + *top).x, pin.y);
        variant.close(&[at + *top, pin, at + *bottom]);
        variant.wires.push((net, vec![pin, corner, at + *top]));
        let places = vec![(corner, Way::Up), (corner, way)];
        variant.joints.push(Joint { net, places });
        bottoms.push(at + *bottom);
    }
    let y = bottoms.iter().map(|b| b.y).max()? + 1;
    let along: Vec<Cell> = bottoms.iter().map(|b| Cell::new(b.x, y)).collect();
    variant
        .wires
        .push((ground, vec![bottoms[0], along[0], along[1], bottoms[1]]));
    let middle = Cell::new(along[0].x.midpoint(along[1].x), y);
    let places = vec![(middle, Way::Down), (along[0], Way::Left), (along[1], Way::Right)];
    variant.joints.push(Joint { net: ground, places });
    Some(variant)
}

/// The nearest place for a capacitor below and beside the end of the crystal, where it touches nothing.
fn room_beside(solid: &[Area], capacitor: &Outline, top: Cell, pin: Cell, way: Way) -> Option<Cell> {
    (1..=12).find_map(|far| {
        let at = pin.step(way, far) + Cell::new(0, 2) - top;
        let meets = |area: &Area| solid.iter().any(|other| other.grown(1).meets(&area.moved(at)));
        (!capacitor.solid.iter().any(meets)).then_some(at)
    })
}
