//! Which way a part looks out of the board, read from its footprint.

use std::sync::Arc;

use ecad_edit::{Item, around, body};
use ecad_model::{Board, Footprint, LayerKind, MM, Nm, Pad, Placement, Rect, Shape, ShapeKind, Side};

/// Keeps what is printed off the line that the board is cut along.
const SILK_GAP: Nm = MM / 10;

/// The way out of the board in the part's own drawing, in degrees anticlockwise from its right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Facing {
    pub angle: f64,
    /// Whether the drawing shows it to open that way, rather than up as a pin header does.
    pub opens: bool,
    /// How far out the line is that its footprint marks as the edge of the board.
    pub edge: Option<Nm>,
    /// How far its body goes over the edge.
    pub overhang: Nm,
    /// How far its body with the drawing of it, and its pads, reach that way from its place.
    pub front: Nm,
    pub pads: Nm,
}

/// A connector for a plug from the side has its body reach out over its pads on that side. Where it reaches out on
/// none, it stands with its long side to the edge. A terminal block has most of its body behind the pads instead.
pub(crate) fn facing(board: &Board, part: &Footprint) -> Facing {
    let is_on = |kind: LayerKind| move |shape: &&Shape| board.layers[shape.layer.0 as usize].kind == kind;
    // The middle of a line is where its body ends.
    let fab = drawn(part.shapes.iter().filter(is_on(LayerKind::Fab)), |_| 0);
    let silk = drawn(part.shapes.iter().filter(is_on(LayerKind::Silk)), |shape| shape.width);
    let pads = box_of_pads(part);
    let outside = if fab.is_empty() { pads } else { fab };
    let ways = [0.0, 90.0, 180.0, 270.0];
    let over = |angle: f64| side(outside, angle) - side(pads, angle);
    let flat = |angle: f64| -side(outside, angle) - side(outside, angle + 180.0);
    // The first of equals would be the right, and most drawings have the edge below.
    let widest = ways.into_iter().max_by_key(|&angle| (over(angle), flat(angle)));
    let wires = wire_side(part);
    let angle = wires.or(widest).unwrap_or(270.0);
    let is_marked = part
        .texts
        .iter()
        .any(|text| text.text.to_lowercase().contains("pcb edge"));
    let lines = part.shapes.iter().filter(is_on(LayerKind::User));
    let edges = lines.filter_map(|shape| edge_line(shape, angle)).filter(|_| is_marked);
    let edge = edges.max();
    let overhang = edge.map_or(0, |edge| side(outside, angle) - edge);
    Facing {
        angle,
        opens: match wires {
            Some(_) => !part.library.contains("Vertical"),
            None => edge.is_some() || over(angle) > over(angle + 180.0),
        },
        edge,
        overhang: overhang.max(0),
        front: side(outside, angle).max(side(silk, angle) + SILK_GAP),
        pads: side(pads, angle),
    }
}

/// Where the wires go into a terminal block. KiCad draws all of them with that side below the pads.
fn wire_side(part: &Footprint) -> Option<f64> {
    let is_terminal_block = part.library.contains("TerminalBlock");
    is_terminal_block.then_some(if part.side == Side::Bottom { 90.0 } else { 270.0 })
}

/// How far a box reaches from the origin in one of the four ways.
fn side(area: Rect, angle: f64) -> Nm {
    match angle.rem_euclid(360.0) as i32 / 90 {
        0 => area.max.x,
        1 => -area.min.y,
        2 => -area.min.x,
        _ => area.max.y,
    }
}

/// How far out a line is that runs across a way.
fn edge_line(shape: &Shape, angle: f64) -> Option<Nm> {
    let ShapeKind::Line { start, end } = shape.kind else {
        return None;
    };
    let line = Rect::around([start, end]);
    let is_across = side(line, angle) == -side(line, angle + 180.0);
    is_across.then(|| side(line, angle))
}

/// The box round shapes whose lines are as wide as `width` says.
fn drawn<'a>(shapes: impl Iterator<Item = &'a Shape>, width: fn(&Shape) -> Nm) -> Rect {
    let shapes: Vec<Shape> = shapes
        .map(|shape| Shape {
            width: width(shape),
            ..shape.clone()
        })
        .collect();
    let board = Board {
        shapes: Arc::new(shapes),
        ..Board::default()
    };
    around((0..board.shapes.len() as u32).map(|n| body(&board, Item::Shape(n))))
}

fn box_of_pads(part: &Footprint) -> Rect {
    let turned_back = |pad: &Pad| Pad {
        angle: pad.angle - part.place.angle,
        ..pad.clone()
    };
    let bare = Footprint {
        place: Placement::default(),
        pads: part.pads.iter().map(turned_back).collect(),
        ..Footprint::default()
    };
    let board = Board {
        footprints: Arc::new(vec![Arc::new(bare)]),
        ..Board::default()
    };
    body(&board, Item::Footprint(0))
}
