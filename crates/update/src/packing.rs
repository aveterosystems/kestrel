//! Where new parts go: beside the board, in a block for each sheet.

use std::collections::BTreeMap;
use std::sync::Arc;

use ecad_edit::{Item, PartUpdate, around, body};
use ecad_model::{Board, MM, Nm, Point, Rect};

/// Between two parts.
const GAP: Nm = MM;
/// Between two blocks, and between the board and the first.
const WIDE_GAP: Nm = 5 * MM;
/// Parts stand on this grid.
const GRID: Nm = MM / 10;
/// Where they start on a board with nothing on it: well inside the smallest page.
const START: Point = Point { x: 40 * MM, y: 40 * MM };

/// Gives new parts their places, to the right of everything that is there.
pub(crate) fn place(new: &mut [(Point, PartUpdate)], board: &Board) {
    let bodies = bodies(new);
    let mut sheets: BTreeMap<Arc<str>, Vec<usize>> = BTreeMap::new();
    for (at, (_, part)) in new.iter().enumerate() {
        sheets.entry(sheet(part)).or_default().push(at);
    }
    let blocks: Vec<(Vec<usize>, Packed)> = sheets
        .into_values()
        .map(|parts| {
            let sizes: Vec<_> = parts.iter().map(|&p| size(&bodies[p])).collect();
            let packed = pack(&sizes, GAP);
            (parts, packed)
        })
        .collect();
    let sizes: Vec<_> = blocks.iter().map(|(_, packed)| packed.size).collect();
    let origin = beside(board);
    for ((parts, inside), corner) in blocks.iter().zip(pack(&sizes, WIDE_GAP).corners) {
        for (&part, own) in parts.iter().zip(&inside.corners) {
            // From the corner of its box to its own place.
            let at = origin + corner + *own - bodies[part].min;
            new[part].0 = Point::new(up(at.x), up(at.y));
        }
    }
}

fn sheet(part: &PartUpdate) -> Arc<str> {
    let field = part.fields.iter().find(|(name, _)| &**name == "Sheetname");
    field.map(|(_, value)| value.clone()).unwrap_or_default()
}

/// The box round each part, as it would be at the origin.
fn bodies(new: &[(Point, PartUpdate)]) -> Vec<Rect> {
    let parts = new.iter().filter_map(|(_, part)| part.footprint.as_ref());
    let board = Board {
        footprints: Arc::new(parts.map(|(_, from)| Arc::new(from.footprint.clone())).collect()),
        ..Default::default()
    };
    (0..new.len() as u32)
        .map(|n| body(&board, Item::Footprint(n)))
        .collect()
}

/// Room for a box, with what putting it on the grid may take.
fn size(r: &Rect) -> (Nm, Nm) {
    (r.max.x - r.min.x + GRID, r.max.y - r.min.y + GRID)
}

fn up(v: Nm) -> Nm {
    (v + GRID - 1).div_euclid(GRID) * GRID
}

fn beside(board: &Board) -> Point {
    let all = [
        (board.footprints.len(), Item::Footprint as fn(u32) -> Item),
        (board.tracks.len(), Item::Track),
        (board.vias.len(), Item::Via),
        (board.zones.len(), Item::Zone),
        (board.shapes.len(), Item::Shape),
        (board.texts.len(), Item::Text),
    ];
    let items = all.into_iter().flat_map(|(count, kind)| (0..count as u32).map(kind));
    let taken = around(items.map(|item| body(board, item)));
    if taken.is_empty() {
        return START;
    }
    Point::new(taken.max.x + WIDE_GAP, taken.min.y)
}

struct Packed {
    /// The upper left corner of each box, in the order they were given.
    corners: Vec<Point>,
    size: (Nm, Nm),
}

/// Puts boxes into rows, the highest first, so that the whole is about as wide as it is high.
fn pack(sizes: &[(Nm, Nm)], gap: Nm) -> Packed {
    let area: f64 = sizes.iter().map(|&(w, h)| (w + gap) as f64 * (h + gap) as f64).sum();
    let widest = sizes.iter().map(|s| s.0).max().unwrap_or(0);
    // Rows are never quite full.
    let width = widest.max((area * 1.2).sqrt() as Nm);
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by_key(|&n| std::cmp::Reverse(sizes[n].1));
    let mut packed = Packed {
        corners: vec![Point::ZERO; sizes.len()],
        size: (0, 0),
    };
    let (mut x, mut y, mut row) = (0, 0, 0);
    for n in order {
        let (w, h) = sizes[n];
        if x > 0 && x + w > width {
            (x, y, row) = (0, y + row + gap, 0);
        }
        packed.corners[n] = Point::new(x, y);
        packed.size = (packed.size.0.max(x + w), packed.size.1.max(y + h));
        (x, row) = (x + w + gap, row.max(h));
    }
    packed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_never_overlap_and_the_whole_is_about_square() {
        let sizes: Vec<(Nm, Nm)> = (1..60)
            .map(|n| (n * 37 % 23 * MM + MM, n * 53 % 17 * MM + MM))
            .collect();
        let packed = pack(&sizes, GAP);
        let boxes: Vec<Rect> = std::iter::zip(&packed.corners, &sizes)
            .map(|(&at, &(w, h))| Rect::around([at, at + Point::new(w, h)]))
            .collect();
        for (n, a) in boxes.iter().enumerate() {
            assert!(a.max.x <= packed.size.0 && a.max.y <= packed.size.1);
            for b in &boxes[..n] {
                let apart = (a.min.x - b.max.x)
                    .max(b.min.x - a.max.x)
                    .max(a.min.y - b.max.y)
                    .max(b.min.y - a.max.y);
                assert!(apart >= GAP, "{a:?} {b:?}");
            }
        }
        let (w, h) = packed.size;
        assert!(w < 2 * h && h < 2 * w, "{w} by {h}");
        let used: Nm = sizes.iter().map(|(w, h)| w * h / MM).sum();
        assert!(used * 2 > w / MM * h, "half of it or more is parts");
    }
}
