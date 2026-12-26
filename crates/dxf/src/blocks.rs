//! The walk over a drawing, into the blocks that `INSERT` uses again, each moved, scaled and turned as it is
//! inserted.

use std::collections::{BTreeMap, HashMap};

use dxf::entities::{Entity, Insert};
use dxf::{Block, Drawing};

use crate::entities::{Made, made, xy};
use crate::pieces::{Affine, Drawn};

/// Blocks within blocks deeper than this are left out, which also ends a block that inserts itself.
const DEEPEST: u8 = 16;

/// Line weights in hundredths of a millimetre that stand for something else.
const BY_LAYER: i16 = -1;

/// What a walk over a drawing found.
pub(crate) struct Walk<'a> {
    blocks: HashMap<&'a str, &'a Block>,
    /// The line weight of each layer, in hundredths of a millimetre.
    layers: HashMap<&'a str, i16>,
    /// Curves that become lines stay this close, in the drawing's units.
    tolerance: f64,
    pub drawn: Vec<Drawn>,
    pub left_out: BTreeMap<&'static str, usize>,
}

impl<'a> Walk<'a> {
    /// Everything in the drawing outside its blocks, and what that inserts.
    pub(crate) fn drawing(drawing: &'a Drawing, tolerance: f64) -> Self {
        let mut walk = Self {
            blocks: drawing.blocks().map(|b| (b.name.as_str(), b)).collect(),
            layers: drawing
                .layers()
                .map(|l| (l.name.as_str(), l.line_weight.raw_value()))
                .collect(),
            tolerance,
            drawn: Vec::new(),
            left_out: BTreeMap::new(),
        };
        for entity in drawing.entities() {
            walk.entity(entity, &Affine::IDENTITY, 0);
        }
        walk
    }

    fn entity(&mut self, entity: &'a Entity, place: &Affine, depth: u8) {
        if !entity.common.is_visible || entity.common.is_in_paper_space {
            return;
        }
        match made(&entity.specific, self.tolerance) {
            Made::Pieces(pieces) => {
                let width = self.width(entity);
                for piece in pieces {
                    match piece.moved(place) {
                        Some(piece) => self.drawn.push(Drawn { piece, width }),
                        None => self.leave_out("arcs stretched unevenly by a block"),
                    }
                }
            }
            Made::Insert(insert) => self.insert(insert, place, depth),
            Made::LeftOut(kind) => self.leave_out(kind),
        }
    }

    /// Each copy of a block, as many as its rows and columns ask for.
    fn insert(&mut self, insert: &'a Insert, place: &Affine, depth: u8) {
        let Some(block) = self.blocks.get(insert.name.as_str()).copied() else {
            return self.leave_out("blocks that are missing");
        };
        if depth >= DEEPEST {
            return self.leave_out("blocks nested too deep");
        }
        let flip = if insert.extrusion_direction.z < 0. { -1. } else { 1. };
        let base = xy(&block.base_point);
        let (sx, sy) = (insert.x_scale_factor * flip, insert.y_scale_factor);
        let rotation = insert.rotation * flip;
        for row in 0..insert.row_count.max(1) {
            for column in 0..insert.column_count.max(1) {
                let along = Affine::new([1., 1.], rotation, [0., 0.]).apply([
                    f64::from(column) * insert.column_spacing,
                    f64::from(row) * insert.row_spacing,
                ]);
                let at = [insert.location.x * flip + along[0], insert.location.y + along[1]];
                let turned = Affine::new([sx, sy], rotation, at);
                let from_base = Affine::new([1., 1.], 0., [-base[0], -base[1]]);
                let copy = place.then_after(&turned.then_after(&from_base));
                for entity in &block.entities {
                    self.entity(entity, &copy, depth + 1);
                }
            }
        }
    }

    /// In millimetres, from the entity or its layer. `None` when neither says, or when it is up to the block. A
    /// weight of zero is what a reader gives when the file says nothing, and no width for a board either.
    ///
    /// shortcut: a weight left to the block takes the user's width instead of that of the insert; change when a
    /// drawing needs it.
    fn width(&self, entity: &Entity) -> Option<f64> {
        let mut weight = entity.common.lineweight_enum_value;
        if weight == BY_LAYER {
            weight = self.layers.get(entity.common.layer.as_str()).copied().unwrap_or(-3);
        }
        (weight > 0).then(|| f64::from(weight) / 100.)
    }

    fn leave_out(&mut self, kind: &'static str) {
        *self.left_out.entry(kind).or_default() += 1;
    }
}
