//! Which way a part looks out of the board, read from its footprint.

use std::{collections::BTreeMap, sync::Arc};

use ecad_edit::{Item, around, body};
use ecad_model::{
    Board, Footprint, LayerId, LayerKind, LayerSet, MM, Nm, Pad, Placement, Rect, Shape, ShapeKind, Side,
};
use ecad_rules::limits_in_force;

/// Keeps what is printed off the line that the board is cut along.
const SILK_GAP: Nm = MM / 10;

/// Fewer pads without paste are test points or a jumper.
const CONTACTS: usize = 4;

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
    /// How far its body with the drawing of it, its pads and its courtyard reach that way from its place.
    pub front: Nm,
    pub pads: Nm,
    pub courtyard: Nm,
}

impl Facing {
    /// How far the edge is from the place of the part when that is at it. What reaches over the edge is drawn so on
    /// purpose. Otherwise the pads keep their distance from it.
    pub fn to_edge(self, board: &Board) -> Nm {
        let clearance = limits_in_force(&board.limits).edge_clearance.unwrap_or(0);
        match self.overhang {
            0 => self.front.max(self.pads + clearance),
            over => self.front - over,
        }
    }
}

/// The contacts of a card go into a socket by their ends. Any other connector for a plug from the side has its body
/// reach out over its pads on that side. Where it reaches out on none, it stands with its long side to the edge. A
/// terminal block has most of its body behind the pads instead.
pub(crate) fn facing(board: &Board, part: &Footprint) -> Facing {
    if let Some(card) = card_edge(board, part) {
        return card;
    }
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
    let is_marked = part
        .texts
        .iter()
        .any(|text| text.text.to_lowercase().contains("pcb edge"));
    let edge_at = |angle: f64| {
        let lines = part.shapes.iter().filter(is_on(LayerKind::User)).filter(|_| is_marked);
        lines.filter_map(|shape| Some(edge_line(shape, angle)?.0)).max()
    };
    // The body may reach out on another side as well.
    let marked = ways.into_iter().filter(|&angle| edge_at(angle) > Some(0));
    let marked = marked.max_by_key(|&angle| (over(angle), flat(angle)));
    let wires = wire_side(part);
    let angle = wires.or(marked).or(widest).unwrap_or(270.0);
    let edge = edge_at(angle);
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
        courtyard: courtyard(board, part, angle),
    }
}

/// Where the wires go into a terminal block. KiCad draws all of them with that side below the pads.
fn wire_side(part: &Footprint) -> Option<f64> {
    let is_terminal_block = part.library.contains("TerminalBlock");
    is_terminal_block.then_some(if part.side == Side::Bottom { 90.0 } else { 270.0 })
}

/// The way out of a card that goes into a socket. Its contacts are bare copper without solder paste, and they lie along
/// the way out with their ends next to the line that the board is cut along. Where the part doesn't draw that line, the
/// end of its body stands for it.
fn card_edge(board: &Board, part: &Footprint) -> Option<Facing> {
    let is_on = |layers: LayerSet, kind: LayerKind| {
        let mut all = (0u8..).map(LayerId).zip(board.layers.iter());
        all.any(|(id, layer)| layer.kind == kind && layers.contains(id))
    };
    let is_contact = |pad: &&Pad| pad.drill.is_none() && !is_on(pad.layers, LayerKind::Paste);
    let contacts: Vec<Pad> = part.pads.iter().filter(is_contact).cloned().collect();
    if contacts.len() < CONTACTS || contacts.len() * 2 <= part.pads.len() {
        return None;
    }
    // Lying across or along the drawing, by the most of them.
    let is_level = |pad: &&Pad| {
        let (width, height) = pad.size;
        let turned = ((pad.angle - part.place.angle) / 90.0).round() as i64 % 2 != 0;
        (width > height) != turned
    };
    let level = contacts.iter().filter(is_level).count() * 2 > contacts.len();
    let ways = if level { [0.0, 180.0] } else { [270.0, 90.0] };
    let ends = box_of_pads(&Footprint {
        place: part.place,
        pads: contacts,
        ..Footprint::default()
    });
    let width = |angle: f64| side(ends, angle + 90.0) + side(ends, angle - 90.0);
    // Slots between the contacts have short lines the same way.
    let next_line = |kind: LayerKind, angle: f64| {
        let mut lines: BTreeMap<Nm, Nm> = BTreeMap::new();
        for shape in &part.shapes {
            if board.layers[shape.layer.0 as usize].kind == kind
                && let Some((line, length)) = edge_line(shape, angle)
            {
                *lines.entry(line).or_default() += length;
            }
        }
        let long = lines.into_iter().filter(|(_, length)| length * 2 >= width(angle));
        long.map(|(line, _)| line)
            .min_by_key(|line| (line - side(ends, angle)).abs())
    };
    [LayerKind::Edge, LayerKind::Fab].into_iter().find_map(|kind| {
        let lines = ways
            .into_iter()
            .filter_map(|angle| Some((angle, next_line(kind, angle)?)));
        let (angle, front) = lines.min_by_key(|&(angle, line)| (line - side(ends, angle)).abs())?;
        let pads = side(ends, angle);
        Some(Facing {
            angle,
            opens: true,
            edge: Some(front),
            overhang: 0,
            front: front.max(pads),
            pads,
            courtyard: courtyard(board, part, angle),
        })
    })
}

/// How far the courtyard of a part, pads included, reaches one way.
fn courtyard(board: &Board, part: &Footprint, angle: f64) -> Nm {
    let is_yard = |shape: &&Shape| board.layers[shape.layer.0 as usize].kind == LayerKind::Courtyard;
    let yard = drawn(part.shapes.iter().filter(is_yard), |_| 0);
    side(yard.union(box_of_pads(part)), angle)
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

/// How far out a line is that runs across a way, and how long it is.
fn edge_line(shape: &Shape, angle: f64) -> Option<(Nm, Nm)> {
    let ShapeKind::Line { start, end } = shape.kind else {
        return None;
    };
    let line = Rect::around([start, end]);
    let is_across = side(line, angle) == -side(line, angle + 180.0);
    is_across.then(|| (side(line, angle), side(line, angle + 90.0) + side(line, angle - 90.0)))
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

pub(super) fn box_of_pads(part: &Footprint) -> Rect {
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
