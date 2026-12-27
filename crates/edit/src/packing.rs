//! Boxes put side by side without overlapping, and the parts of a board gathered that way.

use ecad_model::{Board, MM, Nm, Placement, Point, Rect};

use crate::bounds::body;
use crate::command::{Command, PartPlace};
use crate::item::Item;

/// Between two parts.
const GAP: Nm = MM;
/// Parts stand on this grid.
const GRID: Nm = MM / 10;

/// Where boxes were put.
pub struct Packed {
    /// The upper left corner of each box, in the order they were given.
    pub corners: Vec<Point>,
    pub size: (Nm, Nm),
}

/// Puts boxes into rows, the highest first, so that the whole is about as wide as it is high.
pub fn pack(sizes: &[(Nm, Nm)], gap: Nm) -> Packed {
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

/// Puts parts side by side, where the first of them is.
pub fn gather(board: &Board, parts: &[u32]) -> Command {
    let there = |&part: &u32| Some((part, board.footprints.get(part as usize)?));
    let parts: Vec<_> = parts.iter().filter_map(there).collect();
    let boxes: Vec<Rect> = parts.iter().map(|(n, _)| body(board, Item::Footprint(*n))).collect();
    // With what putting it on the grid may take.
    let size = |r: &Rect| (r.max.x - r.min.x + GRID, r.max.y - r.min.y + GRID);
    let packed = pack(&boxes.iter().map(size).collect::<Vec<_>>(), GAP);
    let origin = boxes.first().map_or(Point::ZERO, |first| first.min);
    let up = |v: Nm| (v + GRID - 1).div_euclid(GRID) * GRID;
    let places = parts.iter().zip(&boxes).zip(&packed.corners);
    let places = places.map(|((&(part, from), own), &corner)| {
        let at = origin + corner + (from.place.at - own.min);
        PartPlace {
            part,
            place: Placement {
                at: Point::new(up(at.x), up(at.y)),
                ..from.place
            },
            side: from.side,
        }
    });
    Command::Place(places.collect())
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
