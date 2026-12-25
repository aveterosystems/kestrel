//! The corners of an area or a drawing: where they can be taken, and moving, adding and taking one away.
//!
//! Corners are found by where they are, so that the ends of lines that meet move together and the outline of the
//! board stays closed, as KiCad's point editor (`pcbnew/tools/pcb_point_editor.cpp`) keeps them.

use ecad_model::*;

use crate::command::{Command, Error, New};
use crate::item::Item;

/// A place to take an outline by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    /// A corner, which moves.
    Corner(Point),
    /// The middle of a straight edge between two corners, which becomes a new corner when it is dragged.
    Middle(Point, Point),
}

impl Grip {
    /// Where it is drawn.
    pub fn at(&self) -> Point {
        match *self {
            Self::Corner(at) => at,
            Self::Middle(a, b) => Point::new(a.x + (b.x - a.x) / 2, a.y + (b.y - a.y) / 2),
        }
    }
}

const NONE: Error =
    Error::Unfit("Only areas and drawn lines, arcs, circles, boxes and outlines have corners to change.");
const TOO_FEW: Error = Error::Unfit("An outline keeps at least three corners.");

/// The grips of an area or a drawing. None for anything else.
pub fn grips(board: &Board, item: Item) -> Vec<Grip> {
    let Some(form) = Form::of(board, item) else {
        return vec![];
    };
    match form {
        Form::Rings(rings) => rings.iter().flat_map(|ring| ring_grips(ring)).collect(),
        Form::Rect { corners, radius } => {
            let middles = (radius == 0).then(|| (0..4).map(|i| Grip::Middle(corners[i], corners[(i + 1) % 4])));
            corners
                .map(Grip::Corner)
                .into_iter()
                .chain(middles.into_iter().flatten())
                .collect()
        }
        Form::Line(a, b) => vec![Grip::Corner(a), Grip::Corner(b), Grip::Middle(a, b)],
        Form::Arc(arc) => vec![Grip::Corner(arc.start), Grip::Corner(arc.end)],
        Form::Circle { centre, radius } => vec![Grip::Corner(centre), Grip::Corner(centre + Point::new(radius, 0))],
    }
}

/// The straight pieces of its outline, to draw it by.
pub fn edges(board: &Board, item: Item) -> Vec<(Point, Point)> {
    let ring = |ring: &[Point]| {
        (0..ring.len())
            .map(|i| (ring[i], ring[(i + 1) % ring.len()]))
            .collect::<Vec<_>>()
    };
    match Form::of(board, item) {
        Some(Form::Rings(rings)) => rings.iter().flat_map(|r| ring(r)).collect(),
        Some(Form::Rect { corners, .. }) => ring(&corners),
        Some(Form::Line(a, b)) => vec![(a, b)],
        Some(Form::Arc(arc)) => arc.flatten(MM / 200).windows(2).map(|p| (p[0], p[1])).collect(),
        Some(Form::Circle { centre, radius }) => {
            let round = Arc3 {
                start: centre + Point::new(radius, 0),
                mid: centre - Point::new(radius, 0),
                end: centre + Point::new(radius, 0),
            };
            round.flatten(MM / 200).windows(2).map(|p| (p[0], p[1])).collect()
        }
        None => vec![],
    }
}

/// Moves a corner, or makes a new one of the middle of an edge, to a place.
pub fn drag_grip(board: &Board, item: Item, grip: Grip, to: Point) -> Result<Command, Error> {
    let form = Form::of(board, item).ok_or(NONE)?;
    match (grip, form) {
        (Grip::Corner(from), Form::Rings(rings)) => {
            let moved = rings
                .iter()
                .map(|r| r.iter().map(|&p| if p == from { to } else { p }).collect());
            Ok(reshape(item, ShapeKind::Polygon(moved.collect())))
        }
        (Grip::Middle(a, b), Form::Rings(mut rings)) => {
            let (ring, at) = find_edge(&rings, a, b).ok_or(NONE)?;
            rings[ring].insert(at, to);
            Ok(reshape(item, ShapeKind::Polygon(rings)))
        }
        (Grip::Corner(from), Form::Rect { corners, radius }) => {
            let i = corners.iter().position(|&c| c == from).ok_or(NONE)?;
            let (a, b) = (to, corners[(i + 2) % 4]);
            Ok(reshape(item, ShapeKind::Rect { a, b, radius }))
        }
        (Grip::Middle(a, b), Form::Rect { corners, .. }) => {
            let mut ring = corners.to_vec();
            let (_, at) = find_edge(std::slice::from_ref(&ring), a, b).ok_or(NONE)?;
            ring.insert(at, to);
            Ok(replace(board, item, ring))
        }
        (Grip::Corner(from), Form::Line(..) | Form::Arc(_)) => Ok(move_ends(board, item, from, to)),
        (Grip::Middle(a, b), Form::Line(..)) => {
            let Item::Shape(n) = item else { return Err(NONE) };
            let second = Shape {
                kind: ShapeKind::Line { start: to, end: b },
                src: None,
                ..board.shapes[n as usize].clone()
            };
            Ok(Command::Reshape {
                change: vec![(item, ShapeKind::Line { start: a, end: to })],
                remove: vec![],
                add: vec![New::Shape(second)],
            })
        }
        (Grip::Middle(..), Form::Arc(_)) => Err(Error::Unfit("An arc has no corner to add.")),
        // The centre moves the circle, and the point on it makes it larger or smaller.
        (Grip::Corner(from), Form::Circle { centre, radius }) if from == centre => {
            Ok(reshape(item, ShapeKind::Circle { centre: to, radius }))
        }
        (Grip::Corner(_), Form::Circle { centre, .. }) => {
            let radius = centre.distance(to).round() as Nm;
            Ok(reshape(item, ShapeKind::Circle { centre, radius }))
        }
        (Grip::Middle(..), Form::Circle { .. }) => Err(NONE),
    }
}

/// Takes a corner away. Two lines that meet there become one.
pub fn remove_corner(board: &Board, item: Item, at: Point) -> Result<Command, Error> {
    match Form::of(board, item).ok_or(NONE)? {
        Form::Rings(mut rings) => {
            let ring = rings.iter().position(|r| r.contains(&at)).ok_or(NONE)?;
            if rings[ring].len() <= 3 {
                return Err(TOO_FEW);
            }
            rings[ring].retain(|&p| p != at);
            Ok(reshape(item, ShapeKind::Polygon(rings)))
        }
        Form::Rect { corners, .. } => {
            let ring = corners.into_iter().filter(|&c| c != at).collect();
            Ok(replace(board, item, ring))
        }
        Form::Line(..) | Form::Arc(_) => join_lines(board, item, at),
        Form::Circle { .. } => Err(Error::Unfit("A circle has no corner to take away.")),
    }
}

/// What an outline is made of, as far as its corners go.
enum Form {
    Rings(Polygon),
    /// In order round the box.
    Rect {
        corners: [Point; 4],
        radius: Nm,
    },
    Line(Point, Point),
    Arc(Arc3),
    Circle {
        centre: Point,
        radius: Nm,
    },
}

impl Form {
    fn of(board: &Board, item: Item) -> Option<Self> {
        match item {
            Item::Zone(n) => Some(Self::Rings(board.zones.get(n as usize)?.outline.clone())),
            Item::Shape(n) => match &board.shapes.get(n as usize)?.kind {
                ShapeKind::Polygon(rings) => Some(Self::Rings(rings.clone())),
                &ShapeKind::Rect { a, b, radius } => Some(Self::Rect {
                    corners: [a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)],
                    radius,
                }),
                &ShapeKind::Line { start, end } => Some(Self::Line(start, end)),
                ShapeKind::Arc(arc) => Some(Self::Arc(*arc)),
                &ShapeKind::Circle { centre, radius } => Some(Self::Circle { centre, radius }),
                ShapeKind::Bezier(_) => None,
            },
            _ => None,
        }
    }
}

fn ring_grips(ring: &[Point]) -> Vec<Grip> {
    let edges = (0..ring.len()).map(|i| Grip::Middle(ring[i], ring[(i + 1) % ring.len()]));
    ring.iter().map(|&p| Grip::Corner(p)).chain(edges).collect()
}

/// Which ring has the edge from `a` to `b`, and where a corner goes into it.
fn find_edge(rings: &[Vec<Point>], a: Point, b: Point) -> Option<(usize, usize)> {
    rings.iter().enumerate().find_map(|(r, ring)| {
        let i = (0..ring.len()).find(|&i| ring[i] == a && ring[(i + 1) % ring.len()] == b)?;
        Some((r, i + 1))
    })
}

fn reshape(item: Item, kind: ShapeKind) -> Command {
    Command::Reshape {
        change: vec![(item, kind)],
        remove: vec![],
        add: vec![],
    }
}

/// A box becomes an outline with other corners, as a box cannot have them.
fn replace(board: &Board, item: Item, ring: Vec<Point>) -> Command {
    let Item::Shape(n) = item else {
        return reshape(item, ShapeKind::Polygon(vec![ring]));
    };
    let outline = Shape {
        kind: ShapeKind::Polygon(vec![ring]),
        src: None,
        ..board.shapes[n as usize].clone()
    };
    Command::Reshape {
        change: vec![],
        remove: vec![item],
        add: vec![New::Shape(outline)],
    }
}

/// Moves the end of a line or arc, and the ends of the others on its layer that meet it there.
fn move_ends(board: &Board, item: Item, from: Point, to: Point) -> Command {
    let change = meeting(board, item, from)
        .into_iter()
        .filter_map(|n| {
            let kind = match board.shapes[n].kind {
                ShapeKind::Line { start, end } => {
                    let at = |p: Point| if p == from { to } else { p };
                    ShapeKind::Line {
                        start: at(start),
                        end: at(end),
                    }
                }
                ShapeKind::Arc(arc) => ShapeKind::Arc(stretched(arc, from, to)),
                _ => return None,
            };
            Some((Item::Shape(n as u32), kind))
        })
        .collect();
    Command::Reshape {
        change,
        remove: vec![],
        add: vec![],
    }
}

/// The lines and arcs on the layer of `item` with an end at a place, `item` first.
fn meeting(board: &Board, item: Item, at: Point) -> Vec<usize> {
    let Item::Shape(own) = item else { return vec![] };
    let layer = board.shapes[own as usize].layer;
    let ends = |kind: &ShapeKind| match kind {
        ShapeKind::Line { start, end } => [*start, *end].contains(&at),
        ShapeKind::Arc(arc) => [arc.start, arc.end].contains(&at),
        _ => false,
    };
    let others = board
        .shapes
        .iter()
        .enumerate()
        .filter(|(n, s)| *n != own as usize && s.layer == layer);
    let others = others.filter(|(_, s)| ends(&s.kind)).map(|(n, _)| n);
    std::iter::once(own as usize).chain(others).collect()
}

/// The arc with one end somewhere else, the same shape, turned and grown to fit.
fn stretched(arc: Arc3, from: Point, to: Point) -> Arc3 {
    let (start, end) = match (arc.start == from, arc.end == from) {
        (true, true) => (to, to),
        (true, false) => (to, arc.end),
        (false, true) => (arc.start, to),
        (false, false) => return arc,
    };
    let chord = |a: Point, b: Point| [(b.x - a.x) as f64, (b.y - a.y) as f64];
    let ([ux, uy], [vx, vy]) = (chord(arc.start, arc.end), chord(start, end));
    let long = ux * ux + uy * uy;
    if long == 0.0 {
        return Arc3 {
            start,
            mid: arc.mid,
            end,
        };
    }
    // The middle in terms of the old chord, put back in terms of the new one.
    let [mx, my] = chord(arc.start, arc.mid);
    let (along, across) = ((mx * ux + my * uy) / long, (my * ux - mx * uy) / long);
    let mid = Point::new(
        start.x + (along * vx - across * vy).round() as Nm,
        start.y + (along * vy + across * vx).round() as Nm,
    );
    Arc3 { start, mid, end }
}

/// Makes one line of two that meet at a corner.
fn join_lines(board: &Board, item: Item, at: Point) -> Result<Command, Error> {
    let found = meeting(board, item, at);
    let ends: Vec<Point> = found
        .iter()
        .filter_map(|&n| match board.shapes[n].kind {
            ShapeKind::Line { start, end } if start == at => Some(end),
            ShapeKind::Line { start, end } if end == at => Some(start),
            _ => None,
        })
        .collect();
    match (&found[..], &ends[..]) {
        (&[own, other], &[a, b]) if a != b => Ok(Command::Reshape {
            change: vec![(Item::Shape(own as u32), ShapeKind::Line { start: a, end: b })],
            remove: vec![Item::Shape(other as u32)],
            add: vec![],
        }),
        _ => Err(Error::Unfit(
            "Only a corner where two straight lines meet can be taken away.",
        )),
    }
}
