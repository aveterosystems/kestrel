//! What is printed on the silkscreen: marks of parts that reach out of their courtyards, and the texts of the board,
//! which nobody can read under a part.

use ecad_model::*;
use ecad_rules::{Constraint, Item, Rules, shape::Part};

use super::ground::SIDES;
use super::taken::MARGIN;

/// The marks of a part on a side, with half the room between two prints.
pub(super) fn marks(rules: &Rules, f: &Footprint, side: usize) -> Vec<Rect> {
    let Some(layer) = silkscreen(rules.board(), side) else {
        return Vec::new();
    };
    let gap = rules.largest(Constraint::SilkClearance).clamp(0, MARGIN) / 2;
    let shapes = f.shapes.iter().filter(|shape| shape.layer == layer);
    let parts = shapes.flat_map(|shape| rules.outline(Item::Shape(shape, Some(f)), layer).parts);
    parts.map(|part| part.bounds().grown(gap)).collect()
}

/// The texts of the board on both sides. Markings aren't in the way, as they are written anew once the parts stand.
pub(super) fn texts(rules: &Rules) -> [Vec<Rect>; 2] {
    let board = rules.board();
    [0, 1].map(|side| {
        let Some(layer) = silkscreen(board, side) else {
            return Vec::new();
        };
        let texts = board
            .texts
            .iter()
            .filter(|text| text.layer == layer && !text.src.is_some_and(|src| board.markings.contains_key(&src)));
        let bounds = |text| {
            Rect::around(
                rules
                    .outline(Item::Text(text, None), layer)
                    .parts
                    .iter()
                    .flat_map(corners),
            )
        };
        texts.map(bounds).filter(|r| !r.is_empty()).collect()
    })
}

fn corners(part: &Part) -> [Point; 2] {
    let r = part.bounds();
    [r.min, r.max]
}

fn silkscreen(board: &Board, side: usize) -> Option<LayerId> {
    let is_its = |layer: &Layer| layer.kind == LayerKind::Silk && layer.side == SIDES[side];
    board.layers.iter().position(is_its).map(|n| LayerId(n as u8))
}
