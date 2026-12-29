//! How far it is from the copper of one pad to that of another, and from a part to the edge of the board.

use ecad_model::{Board, Footprint, LayerId, LayerKind, Pad, Placement, Rect};

use crate::solid::{self, Solid};

/// The least distance between two pads, in nanometres, as seen from above. Zero when they overlap, whichever layers
/// they are on.
pub fn pad_gap(one: (&Pad, &Placement), other: (&Pad, &Placement)) -> f64 {
    least_gap(&solid::pad(one.0, one.1), &solid::pad(other.0, other.1))
}

/// The least distance between the body of a part, pads included, and the outline of the board, in nanometres. Zero when
/// the part reaches over the edge, and nothing when the board has no outline.
pub fn edge_gap(board: &Board, part: &Footprint) -> Option<f64> {
    gap_to_edge(board, &whole_body(board, part))
}

/// The box round the body of a part, pads included. Nothing for a part without either.
pub fn part_box(board: &Board, part: &Footprint) -> Option<Rect> {
    let boxes = whole_body(board, part).into_iter().map(|piece| piece.bounds);
    boxes.reduce(|all, own| all.union(own))
}

fn whole_body(board: &Board, part: &Footprint) -> Vec<Solid> {
    let mut body: Vec<Solid> = part.pads.iter().flat_map(|pad| solid::pad(pad, &part.place)).collect();
    body.extend(drawn_body(board, part, &part.place));
    body
}

/// What is drawn on the fabrication layers, or without that all but the courtyard, which keeps other parts off and is
/// larger than the part.
pub(crate) fn drawn_body(board: &Board, part: &Footprint, place: &Placement) -> Vec<Solid> {
    let of = |is_in: fn(Option<LayerKind>) -> bool| {
        let mut out = vec![];
        for shape in part.shapes.iter().filter(|shape| is_in(kind(board, shape.layer))) {
            solid::shape(shape, place, &mut out);
        }
        out
    };
    let body = of(|kind| kind == Some(LayerKind::Fab));
    if !body.is_empty() {
        return body;
    }
    of(|kind| !matches!(kind, Some(LayerKind::Courtyard | LayerKind::User)))
}

fn kind(board: &Board, layer: LayerId) -> Option<LayerKind> {
    board.layers.get(usize::from(layer.0)).map(|layer| layer.kind)
}

pub(crate) fn gap_to_edge(board: &Board, body: &[Solid]) -> Option<f64> {
    let mut edge = vec![];
    for shape in board.shapes.iter() {
        if kind(board, shape.layer) == Some(LayerKind::Edge) {
            solid::shape(shape, &Placement::default(), &mut edge);
        }
    }
    (!edge.is_empty() && !body.is_empty()).then(|| least_gap(body, &edge))
}

fn least_gap(some: &[Solid], others: &[Solid]) -> f64 {
    let pairs = some.iter().flat_map(|a| others.iter().map(move |b| (a, b)));
    pairs.map(|(a, b)| a.gap(b)).fold(f64::MAX, f64::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use ecad_model::{Fill, Layer, LineStyle, NetId, PadShape, Point, Shape, ShapeKind, Side, Source, mm};

    #[test]
    fn pads_are_as_far_apart_as_their_edges() {
        let place = |x, y| Placement {
            at: Point::mm(x, y),
            angle: 0.0,
        };
        let pad = |shape| Pad {
            shape,
            size: (mm(1.0), mm(2.0)),
            ..Pad::default()
        };
        let (square, round) = (pad(PadShape::Rect), pad(PadShape::Circle));
        let gap = |a: &Pad, b: &Pad, x, y| pad_gap((a, &place(0.0, 0.0)), (b, &place(x, y)));
        assert_eq!(gap(&square, &square, 3.0, 0.0), 2e6);
        // Corner to corner: 3 across and 4 up.
        assert_eq!(gap(&square, &square, 4.0, 6.0), 5e6);
        assert_eq!(gap(&square, &round, 3.0, 0.0), 2e6);
        assert_eq!(gap(&square, &square, 0.2, 0.1), 0.0);
        // One wholly inside the other.
        let small = Pad {
            size: (mm(0.1), mm(0.1)),
            ..square.clone()
        };
        assert_eq!(gap(&square, &small, 0.0, 0.0), 0.0);
    }

    #[test]
    fn a_part_is_as_far_from_the_edge_as_its_nearest_pad() {
        let line = |x: f64| Shape {
            kind: ShapeKind::Line {
                start: Point::mm(x, -50.0),
                end: Point::mm(x, 50.0),
            },
            width: 0,
            style: LineStyle::Solid,
            fill: Fill::None,
            layer: LayerId(0),
            net: NetId::NONE,
            src: Source::default(),
        };
        let mut board = Board::default();
        let part = |x| Footprint {
            place: Placement {
                at: Point::mm(x, 0.0),
                angle: 0.0,
            },
            pads: vec![Pad {
                size: (mm(1.0), mm(1.0)),
                ..Pad::default()
            }],
            ..Footprint::default()
        };
        assert_eq!(edge_gap(&board, &part(5.0)), None);
        board.layers = Arc::new(vec![Layer {
            name: "Edge.Cuts".into(),
            title: None,
            kind: LayerKind::Edge,
            side: Side::default(),
        }]);
        board.shapes = Arc::new(vec![line(0.0), line(30.0)]);
        assert_eq!(edge_gap(&board, &part(5.0)), Some(4.5e6));
        assert_eq!(edge_gap(&board, &part(29.8)), Some(0.0));
    }
}
