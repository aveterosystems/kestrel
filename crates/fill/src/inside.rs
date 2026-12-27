//! How much filled copper lies inside an outline, for saying whether an area is kept clear, and how much of an outline
//! lies on the board.

use ecad_model::{Board, LayerId, Point, Polygon, Rect};

use crate::{
    edge::board_edge,
    region::{Region, turned_out},
};

/// The copper of all areas on a layer that lies within `outline`, in square nanometres, as they were last filled. The
/// first ring of the outline is its outside, and the others are holes.
pub fn copper_inside(board: &Board, outline: &Polygon, layer: LayerId) -> f64 {
    let (outside, holes) = outline.split_at(outline.len().min(1));
    let turned = |rings: &[Vec<_>]| turned_out(rings.iter().cloned());
    let within = Region::union(&turned(outside)).without(&turned(holes));
    let fills = board.zones.iter().flat_map(|zone| &zone.fills);
    let extent = Rect::around(outline.iter().flatten().copied());
    let is_near = |ring: &[Point]| Rect::around(ring.iter().copied()).intersects(&extent);
    let fills = fills.filter(|fill| fill.layer == layer && is_near(&fill.outline));
    let copper = Region::union(&turned_out(fills.map(|fill| fill.outline.clone())));
    copper.within(&within).area()
}

/// How much of what a closed line has in it is on the board, from 0 to 1: outside its cut-outs and within its edge.
/// `None` when the board has no closed outline.
pub fn share_on_board(board: &Board, ring: &[Point]) -> Option<f64> {
    let edge = board_edge(board)?;
    let ring = Region::union(&turned_out([ring.to_vec()]));
    Some(ring.within(&edge).area() / ring.area().max(1.0))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::{Fill, Layer, LayerKind, LayerSet, LineStyle, NetId, Shape, ShapeKind, Side, Zone, ZoneFill, mm};

    use super::*;

    fn square(from: f64, to: f64) -> Vec<Point> {
        let at = |x, y| Point::new(mm(x), mm(y));
        vec![at(from, from), at(to, from), at(to, to), at(from, to)]
    }

    fn zone(fill: Vec<Point>) -> Arc<Zone> {
        let zone = Zone {
            name: None,
            net: NetId(1),
            layers: LayerSet::from_iter([LayerId(0)]),
            outline: vec![fill.clone()],
            fills: vec![ZoneFill {
                layer: LayerId(0),
                outline: fill,
                island: false,
            }],
            priority: 0,
            clearance: 0,
            min_width: 0,
            join: Default::default(),
            spoke_gap: 0,
            spoke_width: 0,
            pour: Default::default(),
            keepout: None,
            teardrop: false,
            locked: false,
            uuid: 0,
            src: None,
        };
        Arc::new(zone)
    }

    #[test]
    fn only_the_copper_within_the_outline_counts_and_none_twice() {
        let board = Board {
            zones: Arc::new(vec![zone(square(0., 10.)), zone(square(5., 12.))]),
            ..Board::default()
        };
        let inside = |outline: Polygon, layer| copper_inside(&board, &outline, LayerId(layer)) / 1e12;
        assert!((inside(vec![square(8., 20.)], 0) - 16.).abs() < 1e-6);
        assert!((inside(vec![square(0., 4.), square(1., 3.)], 0) - 12.).abs() < 1e-6);
        assert_eq!(inside(vec![square(20., 30.)], 0), 0.);
        assert_eq!(inside(vec![square(0., 10.)], 1), 0.);
    }

    #[test]
    fn what_hangs_over_the_edge_or_a_cut_out_is_not_on_the_board() {
        let on_edge = |from, to| Shape {
            kind: ShapeKind::Rect {
                a: Point::mm(from, from),
                b: Point::mm(to, to),
                radius: 0,
            },
            width: 0,
            style: LineStyle::Solid,
            fill: Fill::None,
            layer: LayerId(0),
            net: NetId::NONE,
            src: None,
        };
        let edge = Layer {
            name: "Edge.Cuts".into(),
            title: None,
            kind: LayerKind::Edge,
            side: Side::Inner,
        };
        let board = Board {
            layers: Arc::new(vec![edge]),
            shapes: vec![on_edge(0., 10.), on_edge(4., 6.)].into(),
            ..Board::default()
        };
        let share = |from, to| share_on_board(&board, &square(from, to)).unwrap();
        assert_eq!(share(1., 3.), 1.);
        assert!((share(8., 12.) - 0.25).abs() < 1e-6);
        assert!((share(5., 7.) - 0.75).abs() < 1e-6);
        assert_eq!(share(20., 30.), 0.);
        assert_eq!(share_on_board(&Board::default(), &square(0., 1.)), None);
    }
}
