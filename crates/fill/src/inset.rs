//! The outline of an area over the whole board: that of the board, so far inside.

use ecad_model::{Board, Nm, Polygon};

use crate::{
    edge::board_edge,
    items::CURVE,
    region::{Corner, Region, ring_area, turned_out},
};

/// How far the line may be from the true curve, as an area that is worked on by hand should have few corners.
const STRAY: Nm = 5_000;

/// The edge of the board moved inwards, with its cut-outs grown by the same as the holes after it. `None` when the board
/// has no closed outline, or when that falls apart into several.
pub fn board_inset(board: &Board, by: Nm) -> Option<Polygon> {
    let within = board_edge(board)?.grown(-by, Corner::Round, CURVE).simpler(STRAY);
    let [piece] = &within.pieces()[..] else {
        return None;
    };
    Some(piece.rings.clone())
}

/// The outline of an area with these spaces cut out. Where that leaves several pieces, it's the largest.
pub fn cut_out(outline: &Polygon, spaces: &[Polygon]) -> Polygon {
    let whole = Region { rings: outline.clone() };
    let left = whole.without(&turned_out(spaces.iter().flatten().cloned()));
    let largest = left.pieces().into_iter().max_by(|a, b| {
        let area = |rings: &Polygon| rings.iter().map(|ring| ring_area(ring)).sum::<f64>();
        area(&a.rings).total_cmp(&area(&b.rings))
    });
    largest.map(|piece| piece.rings.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::{Fill, Layer, LayerId, LayerKind, LineStyle, NetId, Point, Rect, Shape, ShapeKind, Side, mm};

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
            ..Board::default()
        }
    }

    fn rect(from: (f64, f64), to: (f64, f64), radius: f64) -> ShapeKind {
        ShapeKind::Rect {
            a: Point::mm(from.0, from.1),
            b: Point::mm(to.0, to.1),
            radius: mm(radius),
        }
    }

    #[test]
    fn it_follows_round_corners_and_cut_outs_with_few_corners() {
        let plain = board_inset(&board(vec![rect((0., 0.), (30., 20.), 0.)]), mm(0.4)).unwrap();
        assert_eq!((plain.len(), plain[0].len()), (1, 4));
        let round = Rect::around(plain[0].iter().copied());
        assert_eq!((round.min, round.max), (Point::mm(0.4, 0.4), Point::mm(29.6, 19.6)));

        let hole = ShapeKind::Circle {
            centre: Point::mm(15., 10.),
            radius: mm(1.6),
        };
        let shaped = board_inset(&board(vec![rect((0., 0.), (30., 20.), 3.), hole]), mm(0.4)).unwrap();
        assert_eq!(shaped.len(), 2);
        assert!(shaped.iter().all(|ring| ring.len() < 80), "{shaped:?}");
        // The nearest the line comes to the edge, at its corners and halfway between them.
        let nearest = |ring: &[Point], away: &dyn Fn(Point) -> f64| {
            let next = ring.iter().skip(1).chain(ring.first());
            let halfway = ring
                .iter()
                .zip(next)
                .map(|(a, b)| Point::new((a.x + b.x) / 2, (a.y + b.y) / 2));
            ring.iter().copied().chain(halfway).map(away).fold(f64::MAX, f64::min)
        };
        let from_hole = nearest(&shaped[1], &|p| p.distance(Point::mm(15., 10.)) - 1.6e6);
        let from_corner = nearest(&shaped[0], &|p| match p.x < mm(3.) && p.y < mm(3.) {
            true => 3e6 - p.distance(Point::mm(3., 3.)),
            false => f64::MAX,
        });
        assert!((0.394e6..0.406e6).contains(&from_hole), "{from_hole}");
        assert!((0.394e6..0.406e6).contains(&from_corner), "{from_corner}");
    }

    #[test]
    fn a_space_at_the_edge_is_cut_out_and_the_largest_piece_stays() {
        let square = |from: (f64, f64), to: (f64, f64)| {
            let corners = [from, (to.0, from.1), to, (from.0, to.1)];
            vec![corners.map(|(x, y)| Point::mm(x, y)).to_vec()]
        };
        let board = square((0., 0.), (30., 20.));
        let area = |outline: &Polygon| outline.iter().map(|ring| ring_area(ring)).sum::<f64>() / 1e12;
        let notched = cut_out(&board, &[square((10., 15.), (20., 25.))]);
        assert_eq!((notched.len(), area(&notched)), (1, 550.));
        // Drawn the other way round, and right across the board.
        let mut across = square((10., -5.), (15., 25.));
        across[0].reverse();
        let right = cut_out(&board, &[across]);
        assert_eq!((right.len(), area(&right)), (1, 300.));
        assert_eq!(area(&cut_out(&board, &[])), 600.);
    }

    #[test]
    fn several_boards_and_an_open_edge_have_no_such_line() {
        let two = vec![rect((0., 0.), (9., 9.), 0.), rect((20., 0.), (29., 9.), 0.)];
        assert_eq!(board_inset(&board(two), mm(0.4)), None);
        assert_eq!(board_inset(&board(vec![]), mm(0.4)), None);
    }
}
