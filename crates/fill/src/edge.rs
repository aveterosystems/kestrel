//! The board's own shape, from what is drawn on its edge.

use ecad_model::{Board, LayerId, LayerKind, Nm, Placement, Point, Rect, Shape, ShapeKind, needless};

use crate::items::{CURVE, box_line, flat_curve, place_of};
use crate::outline::Ring;
use crate::region::Region;

/// Ends closer than this belong together.
const REACH: Nm = 10_000;

/// The board without its cut-outs. `None` when the lines do not close, and then nothing can be
/// said about what is inside.
pub(crate) fn board_edge(board: &Board) -> Option<Region> {
    let on_edge = |l: LayerId| {
        let layer = board.layers.get(l.0 as usize);
        layer.is_some_and(|l| l.kind == LayerKind::Edge)
    };
    let (mut closed, mut open) = (Vec::new(), Vec::new());
    let mut take = |shape: &Shape, place: Placement| {
        if on_edge(shape.layer) {
            let (line, whole) = middle_line(shape);
            let line = line.into_iter().map(|p| place.apply(p)).collect();
            if whole { &mut closed } else { &mut open }.push(line);
        }
    };
    board.shapes.iter().for_each(|s| take(s, Placement::default()));
    for footprint in board.footprints.iter() {
        let place = place_of(Some(footprint));
        footprint.shapes.iter().for_each(|s| take(s, place));
    }
    closed.extend(chains(open)?);
    let edge = Region::alternating(&closed);
    (!edge.is_empty()).then_some(edge)
}

/// The middle of a drawn line, and whether it closes on itself.
fn middle_line(shape: &Shape) -> (Ring, bool) {
    match &shape.kind {
        ShapeKind::Line { start, end } => (vec![*start, *end], false),
        ShapeKind::Arc(arc) => (arc.flatten(CURVE), arc.start == arc.end),
        ShapeKind::Circle { centre, radius } => (box_line(Rect::around([*centre]).grown(*radius), *radius), true),
        ShapeKind::Rect { a, b, radius } => (box_line(Rect::around([*a, *b]), *radius), true),
        ShapeKind::Polygon(rings) => (rings.first().cloned().unwrap_or_default(), true),
        ShapeKind::Bezier(points) => (flat_curve(*points), false),
    }
}

/// Joins lines end to end. `None` when one of them leads nowhere.
fn chains(mut open: Vec<Ring>) -> Option<Vec<Ring>> {
    let ends = |line: &Ring| line.first().copied().zip(line.last().copied());
    let mut needless = needless(open.iter().map(|line| &**line), REACH).into_iter();
    open.retain(|_| needless.next() != Some(true));
    let mut closed = Vec::new();
    while let Some(mut chain) = open.pop() {
        loop {
            let (start, end) = ends(&chain)?;
            if chain.len() > 2 && start.distance(end) <= REACH as f64 {
                break;
            }
            let gap = |line: &Ring| ends(line).map_or(f64::MAX, |(a, b)| a.distance(end).min(b.distance(end)));
            let gaps = open.iter().map(gap).enumerate();
            let (next, _) = gaps
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .filter(|&(_, gap)| gap <= REACH as f64)?;
            chain.extend(turned_to(open.swap_remove(next), end).into_iter().skip(1));
        }
        closed.push(chain);
    }
    Some(closed)
}

/// The line the way round that starts nearer to a point.
fn turned_to(mut line: Ring, start: Point) -> Ring {
    let away = |p: Option<&Point>| p.map_or(f64::MAX, |p| p.distance(start));
    if away(line.last()) < away(line.first()) {
        line.reverse();
    }
    line
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::{Fill, Layer, LineStyle, MM, NetId, Side};

    use super::*;

    fn board(kinds: Vec<ShapeKind>) -> Board {
        let edge = Layer {
            name: "Edge.Cuts".into(),
            title: None,
            kind: LayerKind::Edge,
            side: Side::Inner,
        };
        let shape = |kind| Shape {
            kind,
            width: 100_000,
            style: LineStyle::Solid,
            fill: Fill::None,
            layer: LayerId(0),
            net: NetId::NONE,
            src: None,
        };
        Board {
            layers: Arc::new(vec![edge]),
            shapes: Arc::new(kinds.into_iter().map(shape).collect()),
            ..Default::default()
        }
    }

    fn line(a: (Nm, Nm), b: (Nm, Nm)) -> ShapeKind {
        ShapeKind::Line {
            start: Point::new(a.0 * MM, a.1 * MM),
            end: Point::new(b.0 * MM, b.1 * MM),
        }
    }

    #[test]
    fn round_corners_and_cut_outs_are_true_to_half_a_micrometre() {
        let round = ShapeKind::Rect {
            a: Point::ZERO,
            b: Point::new(30 * MM, 20 * MM),
            radius: MM,
        };
        let hole = ShapeKind::Circle {
            centre: Point::new(15 * MM, 10 * MM),
            radius: 3 * MM,
        };
        let line = |kind| middle_line(&board(vec![kind]).shapes[0]).0;
        let off = |line: Ring, middle: Point, radius: f64| {
            let next = line.iter().skip(1).chain(line.first());
            let middles = line
                .iter()
                .zip(next)
                .map(|(a, b)| Point::new((a.x + b.x) / 2, (a.y + b.y) / 2));
            let all: Vec<Point> = line.iter().copied().chain(middles).collect();
            all.into_iter()
                .filter(|p| p.x <= middle.x && p.y <= middle.y)
                .map(|p| (p.distance(middle) - radius).abs())
                .fold(0.0, f64::max)
        };
        assert!(off(line(round), Point::new(MM, MM), 1e6) < 500.0);
        assert!(off(line(hole), Point::new(15 * MM, 10 * MM), 3e6) < 500.0);
    }

    #[test]
    fn lines_in_any_order_make_a_board_with_a_cut_out() {
        let sides = [
            ((0, 0), (10, 0)),
            ((0, 10), (0, 0)),
            ((10, 10), (10, 0)),
            ((10, 10), (0, 10)),
        ];
        let mut kinds: Vec<ShapeKind> = sides.map(|(a, b)| line(a, b)).to_vec();
        assert_eq!(board_edge(&board(kinds.clone())).unwrap().area(), 1e14);
        kinds.push(ShapeKind::Rect {
            a: Point::new(2 * MM, 2 * MM),
            b: Point::new(4 * MM, 5 * MM),
            radius: 0,
        });
        assert_eq!(board_edge(&board(kinds.clone())).unwrap().area(), 1e14 - 6e12);
        // Drawn a second time and with a line of 10 nm, as imported boards often are.
        kinds.extend(sides.map(|(a, b)| line(b, a)));
        kinds.push(ShapeKind::Line {
            start: Point::ZERO,
            end: Point::new(10, 0),
        });
        assert_eq!(board_edge(&board(kinds.clone())).unwrap().area(), 1e14 - 6e12);
        kinds.push(line((7, 7), (8, 8)));
        assert_eq!(board_edge(&board(kinds)), None);
    }
}
