//! Every way to draw one part by itself.

use std::sync::Arc;

use super::{Joint, Variant};
use crate::circuit::{Circuit, NetKind, Piece};
use crate::readable::costs::UPRIGHT;
use crate::squares::{Cell, Way};
use crate::symbols::{Outline, Turn, outlines};

/// What it costs to draw a symbol so that its signals run from right to left.
const BACK: i32 = 16;
/// What it costs to draw a connector with its first pin at the bottom.
const HEAD: i32 = 3;
/// The most pins of a small connector.
const SMALL: usize = 4;

pub(super) fn variants(circuit: &Circuit, n: usize) -> Vec<Variant> {
    let piece = &circuit.pieces[n];
    let mut all: Vec<Variant> = Vec::new();
    for (outline, cost) in drawings(piece) {
        let mut variant = Variant {
            cost,
            ..Variant::default()
        };
        variant.add(circuit, n, Cell::default(), &outline);
        join_neighbours(circuit, piece, &outline, &mut variant);
        let is_same = |other: &Variant| other.solid == variant.solid && places(other) == places(&variant);
        if !all.iter().any(is_same) {
            all.push(variant);
        }
    }
    all
}

fn places(variant: &Variant) -> Vec<(usize, Cell)> {
    let mut all: Vec<_> = variant.joints.iter().map(|j| (j.net, j.places[0].0)).collect();
    all.sort_unstable();
    all
}

/// The part turned in every way that people draw it, with what each costs.
pub(super) fn drawings(piece: &Piece) -> Vec<(Arc<Outline>, i32)> {
    let turns = turns(piece);
    let only: Vec<Turn> = turns.iter().map(|turn| turn.0).collect();
    let all = outlines(&piece.def, piece.unit, piece.body, &piece.texts, &only);
    let cost = |turn: Turn| turns.iter().find(|t| t.0 == turn).map_or(0, |t| t.1);
    all.into_iter()
        .map(|o| (cost(o.turn) + o.rank as i32, o))
        .map(|(cost, o)| (Arc::new(o), cost))
        .collect()
}

/// Symbols are drawn for a flow from left to right (IEC 60617, application note A00269), so what has more than two
/// pins stays as the library draws it, unless there is a reason.
fn turns(piece: &Piece) -> Vec<(Turn, i32)> {
    let turn = |quarters, flipped| Turn { quarters, flipped };
    let plain = (Turn::default(), 0);
    let mirrored = turn(0, true);
    let upside_down = turn(2, true);
    let is_free = piece.pins.len() <= 2 || matches!(piece.letters(), "RV" | "FB" | "Y" | "SW");
    match piece.letters() {
        // Readers look for the first pin at the top, so a small one stands on its head only where that saves a crossing.
        _ if piece.is_connector() && piece.pins.len() <= SMALL => {
            vec![plain, (mirrored, 0), (upside_down, HEAD), (turn(2, false), HEAD)]
        }
        _ if piece.is_connector() => vec![plain, (mirrored, 0)],
        _ if is_free => Turn::ALL.map(|turn| (turn, 0)).to_vec(),
        "Q" | "T" => {
            let cost =
                |turn: Turn| i32::from(turn.quarters % 2 == 1) * 2 * UPRIGHT + i32::from(leads_back(turn)) * BACK;
            Turn::ALL.map(|turn| (turn, cost(turn))).to_vec()
        }
        "U" | "IC" if piece.pins.len() > 5 => vec![plain],
        "U" | "IC" => vec![plain, (upside_down, 3)],
        _ => vec![plain, (mirrored, BACK), (upside_down, 3), (turn(2, false), BACK + 3)],
    }
}

/// Whether what was on the left of a symbol is on the right.
fn leads_back(turn: Turn) -> bool {
    turn.quarters == 2 && !turn.flipped || turn.quarters == 0 && turn.flipped
}

/// Joins pins of one net that follow each other on one side, such as the supply pins of a controller, by a wire
/// along them.
fn join_neighbours(circuit: &Circuit, piece: &Piece, outline: &Outline, variant: &mut Variant) {
    for side in Way::ALL {
        let along = |cell: Cell| if side.is_level() { cell.y } else { cell.x };
        let pins = std::iter::zip(&piece.pins, &outline.pins).filter(|(_, at)| at.way == side);
        let mut pins: Vec<(usize, Cell)> = pins.filter_map(|(pin, at)| Some((pin.net?, at.cell?))).collect();
        pins.sort_by_key(|&(net, cell)| (along(cell), net));
        pins.dedup();
        for run in pins.chunk_by(|a, b| a.0 == b.0 && along(b.1) - along(a.1) <= 4 && is_level_with(side, a.1, b.1)) {
            if run.len() > 1 && circuit.nets[run[0].0].kind != NetKind::Signal || run.len() == 2 {
                join(variant, side, run);
            }
        }
    }
}

fn is_level_with(side: Way, a: Cell, b: Cell) -> bool {
    if side.is_level() { a.x == b.x } else { a.y == b.y }
}

fn join(variant: &mut Variant, side: Way, run: &[(usize, Cell)]) {
    let (net, first) = run[0];
    let cells: Vec<Cell> = run.iter().map(|pin| pin.1).collect();
    let rail: Vec<Cell> = cells.iter().map(|cell| cell.step(side, 1)).collect();
    let (start, end) = (first.step(side, 1), cells[cells.len() - 1].step(side, 1));
    variant.close(&cells);
    variant
        .wires
        .extend(std::iter::zip(&cells, &rail).map(|(pin, on)| (net, vec![*pin, *on])));
    variant.wires.push((net, vec![start, end]));
    let (back, on) = if side.is_level() {
        (Way::Up, Way::Down)
    } else {
        (Way::Left, Way::Right)
    };
    let middle = rail[rail.len() / 2];
    let mut places = vec![(start, side), (end, side), (start, back), (end, on)];
    if rail.len() > 2 {
        places.push((middle, side));
    }
    // From the ends it could only turn where the wire from the pin leaves room.
    variant.joints.push(Joint { net, places });
}
