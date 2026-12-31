//! Figures for the parts of a pair where a cut does not meet the partner.
//!
//! On the outside of a bend nothing lies straight across, though the pair stays together. Elsewhere the two have
//! parted, and each runs alone.

use std::collections::HashMap;

use ecad_model::{LayerId, Point};

use super::Piece;

/// What has the partner beside it at both ends and is no longer than this, in nanometres, only goes round a bend.
const BEND: f64 = 1_000_000.0;

/// Gives every piece that can be solved a figure for the pair.
pub(super) fn fill_in(pieces: &mut [Piece]) {
    for stretch in stretches(pieces) {
        let length: f64 = stretch
            .pieces
            .iter()
            .map(|&i| pieces[i].from.distance(pieces[i].to))
            .sum();
        let bend = match stretch.beside[..] {
            [a, b] if length <= BEND => Some((a + b) / 2.0),
            _ => None,
        };
        for i in stretch.pieces {
            let piece = &mut pieces[i];
            // Two tracks that do not reach each other are two lines, one after the other for the current of the pair.
            // Round a bend they reach each other as much as on both sides of it, over whatever lies below this piece.
            piece.differential = piece.impedance.map(|z| 2.0 * z * bend.unwrap_or(1.0));
            piece.apart = bend.is_none();
        }
    }
}

/// Pieces without the partner that touch each other.
struct Stretch {
    pieces: Vec<usize>,
    /// At each place where the partner is beside the track again, the pair's figure as a part of two lines alone.
    beside: Vec<f64>,
}

fn stretches(pieces: &[Piece]) -> Vec<Stretch> {
    let mut at: HashMap<(LayerId, Point), Vec<usize>> = HashMap::new();
    for (i, piece) in pieces.iter().enumerate() {
        for end in [piece.from, piece.to] {
            at.entry((piece.layer, end)).or_default().push(i);
        }
    }
    let alone = |i: usize| pieces[i].differential.is_none() && pieces[i].impedance.is_some();
    let mut seen = vec![false; pieces.len()];
    let mut out = Vec::new();
    for start in (0..pieces.len()).filter(|&i| alone(i)) {
        let mut stretch = Stretch {
            pieces: vec![],
            beside: vec![],
        };
        let mut next = vec![start];
        while let Some(i) = next.pop() {
            if std::mem::replace(&mut seen[i], true) {
                continue;
            }
            stretch.pieces.push(i);
            let touching = [pieces[i].from, pieces[i].to].map(|end| &at[&(pieces[i].layer, end)]);
            for &other in touching.into_iter().flatten() {
                match (pieces[other].differential, pieces[other].impedance) {
                    (Some(pair), Some(alone)) => stretch.beside.push(pair / (2.0 * alone)),
                    (None, Some(_)) => next.push(other),
                    _ => {}
                }
            }
        }
        if !stretch.pieces.is_empty() {
            out.push(stretch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use ecad_model::mm;

    use super::super::Return;
    use super::*;

    #[test]
    fn a_bend_beside_a_hole_in_the_ground_keeps_its_own_impedance() {
        let piece = |from: f64, impedance: f64, differential| Piece {
            track: 0,
            layer: LayerId(0),
            from: Point::mm(from, 0.0),
            to: Point::mm(from + 0.2, 0.0),
            width: mm(0.15),
            impedance: Some(impedance),
            delay: None,
            resistance: None,
            differential,
            apart: false,
            path: Return::Whole,
            planes: [None; 2],
        };
        // The last one crosses the hole. All three pairs lose 5 % to each other.
        let mut pieces = [
            piece(0.0, 50.0, Some(95.0)),
            piece(0.2, 50.0, None),
            piece(0.4, 90.0, Some(171.0)),
        ];
        fill_in(&mut pieces);
        let bend = pieces[1].differential.unwrap();
        assert!((bend - 95.0).abs() < 1e-9 && !pieces[1].apart, "{bend}");
    }
}
