//! How thick each layer is, and how high it lies.

use ecad_model::*;

use super::{Sheet, Slab};

/// What a layer is where the file says nothing, in millimetres: 35 um copper, 10 um mask.
const COPPER: f64 = 0.035;
const MASK: f64 = 0.01;
const BOARD: f64 = 1.6;

/// A layer and how thick it is, in millimetres.
type Thick = (Sheet, f64);

/// The layers of a board from the top. `copper` are those of copper.
pub(super) fn slabs(board: &Board, copper: &[LayerId]) -> Vec<Slab> {
    let given: Vec<Thick> = board
        .stackup
        .iter()
        .filter_map(|s| from_file(board, copper, s))
        .collect();
    let order = given
        .iter()
        .filter_map(|s| if let Sheet::Copper(i) = s.0 { Some(i) } else { None });
    // A stack that misses copper, or has it out of order, says nothing about where the rest lies.
    if copper.is_empty() || !order.eq(0..copper.len()) {
        stacked(plain(copper.len(), to_mm(board.thickness)))
    } else {
        stacked(given)
    }
}

fn from_file(board: &Board, copper: &[LayerId], layer: &StackLayer) -> Option<Thick> {
    let thick = to_mm(layer.thickness).clamp(0.0, 100.0);
    let or = |plain: f64| if thick > 0.0 { thick } else { plain };
    match layer.kind {
        StackKind::Copper(id) => {
            let i = copper.iter().position(|c| *c == id)?;
            Some((Sheet::Copper(i), or(COPPER)))
        }
        StackKind::Core => Some((Sheet::Core, thick)),
        StackKind::Prepreg => Some((Sheet::Prepreg, thick)),
        StackKind::Finish => {
            let own = board.layers.iter().find(|l| l.name == layer.name)?;
            (own.kind == LayerKind::Mask).then(|| (Sheet::Mask, or(MASK)))
        }
    }
}

/// Lays them on each other. The middle of the laminate is the middle of space, so both faces are as far from it.
fn stacked(all: Vec<Thick>) -> Vec<Slab> {
    let inner = |s: &Thick| matches!(s.0, Sheet::Core | Sheet::Prepreg);
    let first = all.iter().position(inner).unwrap_or(0);
    let last = all.iter().rposition(inner).unwrap_or(0);
    let above: f64 = all[..first].iter().map(|s| s.1).sum();
    let within: f64 = all[first..=last].iter().map(|s| s.1).sum();
    let mut z = above + within / 2.0;
    let slab = |(sheet, thick)| {
        let top = z;
        z -= thick;
        Slab { sheet, top, bottom: z }
    };
    all.into_iter().map(slab).collect()
}

/// An even stack for a board that has none in its file.
fn plain(copper: usize, thickness: f64) -> Vec<Thick> {
    let whole = if thickness > 0.05 { thickness } else { BOARD };
    let n = copper.max(1);
    let gaps = copper.saturating_sub(1).max(1);
    let gap = ((whole - 2.0 * MASK - copper as f64 * COPPER) / gaps as f64).max(0.005);
    let mut out = vec![(Sheet::Mask, MASK)];
    for i in 0..n {
        if copper > 0 {
            out.push((Sheet::Copper(i), COPPER));
        }
        if i < gaps {
            // Cores have copper on both sides, so they and the sheets that glue them take turns.
            let core = if gaps % 2 == 1 {
                i % 2 == gaps / 2 % 2
            } else {
                i % 2 == 1
            };
            out.push((if core { Sheet::Core } else { Sheet::Prepreg }, gap));
        }
    }
    out.push((Sheet::Mask, MASK));
    out
}
