//! How far it is from the copper of one pad to that of another, and from a part to the edge of the board.

use ecad_model::{Board, Footprint, LayerId, LayerKind, Nm, Pad, Placement, Point, Rect};

use crate::solid::{self, Solid};

/// The least distance between two pads, in nanometres, as seen from above. Zero when they overlap, whichever layers
/// they are on.
pub fn pad_gap(one: (&Pad, &Placement), other: (&Pad, &Placement)) -> f64 {
    least_gap(&solid::pad(one.0, one.1), &solid::pad(other.0, other.1))
}

/// The least distance between the body of a part, pads included, and the outline of the board, in nanometres. Zero when
/// the part reaches over the edge, and nothing when the board has no outline.
pub fn edge_gap(board: &Board, part: &Footprint) -> Option<f64> {
    let mut body: Vec<Solid> = part.pads.iter().flat_map(|pad| solid::pad(pad, &part.place)).collect();
    body.extend(drawn_body(board, part, &part.place));
    gap_to_edge(board, &body)
}

/// The same from the antenna of a module. That is the end of its body which reaches out furthest past its pads, and it
/// is measured from the middle there, as a side of the module may well lie at another edge. The body of an antenna that
/// is a part by itself ends with its pads, and is measured whole.
pub fn antenna_gap(board: &Board, part: &Footprint) -> Option<f64> {
    let body = drawn_body(board, part, &Placement::default());
    let body = body.iter().fold(Rect::EMPTY, |all, solid| all.union(solid.bounds));
    let pads = Rect::around(part.pads.iter().map(|pad| pad.at));
    let middle = Point::new((body.min.x + body.max.x) / 2, (body.min.y + body.max.y) / 2);
    let size = body.max - body.min;
    // How far it reaches out, and the line from the last pads to the end.
    let across = |pads: Nm, end: Nm| ((end - pads).abs(), [pads, end].map(|x| Point::new(x, middle.y)));
    let down = |pads: Nm, end: Nm| ((end - pads).abs(), [pads, end].map(|y| Point::new(middle.x, y)));
    let ends = [
        across(pads.min.x, body.min.x),
        across(pads.max.x, body.max.x),
        down(pads.min.y, body.min.y),
        down(pads.max.y, body.max.y),
    ];
    let furthest = ends.into_iter().max_by_key(|(out, _)| *out);
    match furthest.filter(|(out, _)| !body.is_empty() && !pads.is_empty() && out * 5 > size.x.max(size.y)) {
        Some((_, [from, to])) => {
            let line = Solid::line(part.place.apply(from), part.place.apply(to), 0.0);
            gap_to_edge(board, &[line])
        }
        None => edge_gap(board, part),
    }
}

/// What is drawn on the fabrication layers, or without that all but the courtyard, which keeps other parts off and is
/// larger than the part.
fn drawn_body(board: &Board, part: &Footprint, place: &Placement) -> Vec<Solid> {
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

fn gap_to_edge(board: &Board, body: &[Solid]) -> Option<f64> {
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

    use ecad_model::{Fill, Layer, LineStyle, NetId, PadShape, Shape, ShapeKind, Side, Source, mm};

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

    /// A module of 18 mm by 20 mm with its antenna at the top, and a courtyard that keeps 5 mm around that clear.
    #[test]
    fn a_module_is_as_far_from_the_edge_as_its_antenna() {
        let layer = |kind| Layer {
            name: "".into(),
            title: None,
            kind,
            side: Side::default(),
        };
        let shape = |a, b, layer| Shape {
            kind: ShapeKind::Rect { a, b, radius: 0 },
            width: 0,
            style: LineStyle::Solid,
            fill: Fill::None,
            layer: LayerId(layer),
            net: NetId::NONE,
            src: Source::default(),
        };
        let board = Board {
            layers: Arc::new(
                [LayerKind::Edge, LayerKind::Fab, LayerKind::Courtyard]
                    .map(layer)
                    .to_vec(),
            ),
            shapes: Arc::new(vec![shape(Point::ZERO, Point::mm(100.0, 100.0), 0)]),
            ..Board::default()
        };
        let pads = [(-8.5, -5.0), (8.5, -5.0), (0.0, 6.0)].map(|(x, y)| Pad {
            at: Point::mm(x, y),
            size: (mm(1.0), mm(1.0)),
            ..Pad::default()
        });
        let module = |x, y, angle| Footprint {
            place: Placement {
                at: Point::mm(x, y),
                angle,
            },
            pads: pads.to_vec(),
            shapes: vec![
                shape(Point::mm(-9.0, -13.0), Point::mm(9.0, 7.0), 1),
                shape(Point::mm(-14.0, -18.0), Point::mm(14.0, 7.5), 2),
            ],
            ..Footprint::default()
        };
        // Its courtyard touches the edge, its antenna is as far inside as that reaches out.
        assert_eq!(antenna_gap(&board, &module(50.0, 18.0, 0.0)), Some(5e6));
        assert_eq!(antenna_gap(&board, &module(50.0, 13.0, 0.0)), Some(0.0));
        assert_eq!(antenna_gap(&board, &module(50.0, 9.0, 0.0)), Some(0.0));
        // Turned to the left.
        assert_eq!(antenna_gap(&board, &module(15.0, 50.0, 90.0)), Some(2e6));
        // Its side is at the edge, and the antenna looks into the board.
        assert_eq!(edge_gap(&board, &module(9.0, 50.0, 0.0)), Some(0.0));
        assert_eq!(antenna_gap(&board, &module(9.0, 50.0, 0.0)), Some(9e6));
        // One whose pads reach to its ends is measured whole.
        let small = Footprint {
            pads: vec![pads[0].clone(), pads[1].clone()],
            shapes: vec![shape(Point::mm(-9.0, -6.0), Point::mm(9.0, -4.0), 1)],
            ..module(50.0, 18.0, 0.0)
        };
        assert_eq!(antenna_gap(&board, &small), Some(12e6));
    }
}
