//! Drawing the outline of the board and the cut-outs in it.

use std::collections::BTreeSet;

use ecad_edit::{Command, Item, New, around, body};
use ecad_fill::share_on_board;
use ecad_model::{Board, LayerId, LayerKind, MM, Nm, Placement, Point, Rect, Shape, ShapeKind};
use ecad_rules::shape::{Outline as OutlineOf, drawing};
use serde_json::json;

use crate::{
    Action, Done, Kind, Run,
    following::follow,
    given::Given,
    words::{counted, mm},
};

/// What the edge of the board becomes.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    /// In place of the outline there is, and of its cut-outs. `None` keeps both.
    pub edge: Option<Edge>,
    /// Holes in the board, such as slots.
    pub cutouts: Vec<Vec<Point>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Edge {
    /// Rounded if `radius` is above zero.
    Rectangle { width: Nm, height: Nm, radius: Nm },
    /// Straight lines from each corner to the next.
    Corners(Vec<Point>),
}

/// Where the first outline begins: well inside the page, on a round figure.
const CORNER: Point = Point {
    x: 100 * MM,
    y: 60 * MM,
};
/// Between an outline and the parts that wait beside it.
const GAP: Nm = 10 * MM;

pub(crate) const KIND: Kind = Kind {
    name: "set_outline",
    about: "Draws the board outline anew: a rectangle, whose top left corner stays, or any shape by corners_mm. \
            Alone, cutouts_mm adds holes and slots.",
    takes: || {
        let corners = json!({ "type": "array", "items": { "type": "array", "items": { "type": "number" } } });
        let mut cutouts = json!({ "type": "array", "description": "The corners of each." });
        cutouts["items"] = corners.clone();
        json!({
            "width_mm": { "type": "number" },
            "height_mm": { "type": "number" },
            "radius_mm": { "type": "number" },
            "corners_mm": corners,
            "cutouts_mm": cutouts,
        })
    },
    needs: &[],
    verbs: ("Drawing", "Drew", "Couldn't draw"),
    object: "the outline",
    needs_board: false,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let is_given = |key: &str| !given.given[key].is_null();
    let cutouts = given.outlines("cutouts_mm")?;
    let edge = match (
        given.corners("corners_mm")?,
        is_given("width_mm") || is_given("height_mm"),
    ) {
        (Some(_), true) => return Err("Give corners_mm, or width_mm and height_mm.".into()),
        (Some(corners), false) => Some(Edge::Corners(corners)),
        (None, true) => Some(rectangle(given)?),
        (None, false) if cutouts.is_empty() => return Err("set_outline needs width_mm and height_mm.".into()),
        (None, false) => None,
    };
    Ok(Action::SetOutline(Outline { edge, cutouts }))
}

fn rectangle(given: &Given) -> Result<Edge, String> {
    let side = |key: &str| match given.given[key].is_null() {
        true => Err(format!("set_outline needs {key}.")),
        false => given.length(key, 0, 3.0..=1000.0),
    };
    let (width, height) = (side("width_mm")?, side("height_mm")?);
    let radius = given.length("radius_mm", 0, 0.0..=500.0)?;
    if radius * 2 > width.min(height) {
        return Err("radius_mm is more than half the shorter side.".into());
    }
    Ok(Edge::Rectangle { width, height, radius })
}

pub(crate) fn run(outline: &Outline, run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let mut commands = Vec::new();
    let mut said = String::new();
    if let Some(edge) = &outline.edge {
        let (new, round) = edge_of(board, edge)?;
        let old = pieces(board);
        said = says(round);
        commands.extend((!old.is_empty()).then_some(Command::Delete { items: old }));
        commands.push(Command::Add(new));
    }
    let mut with = board.clone();
    for command in &commands {
        with = command.on(&with).map_err(|why| why.to_string())?.board;
    }
    for cutout in &outline.cutouts {
        // One at a time, so that two that overlap are refused.
        let cut = Command::Add(cut(&with, cutout)?);
        with = cut.on(&with).map_err(|why| why.to_string())?.board;
        commands.push(cut);
    }
    let follow = follow(board, &with);
    if outline.edge.is_some() {
        said += &follow.as_ref().map_or(String::new(), |(_, count)| match count {
            1 => " The copper area at its edge goes along.".into(),
            count => format!(" The {count} copper areas at its edge go along."),
        });
    }
    if !outline.cutouts.is_empty() {
        let count = counted(outline.cutouts.len(), "cut-out");
        said = match said.is_empty() {
            true => format!("Added {count} to the outline."),
            false => format!("{said} It has {count}."),
        };
    }
    commands.extend(follow.map(|(command, _)| command));
    Ok(Done::new(commands, said))
}

/// The lines of a new edge, and the box round it.
fn edge_of(board: &Board, edge: &Edge) -> Result<(Vec<New>, Rect), String> {
    match edge {
        Edge::Rectangle { width, height, radius } => {
            let a = match self::edge(board) {
                Some(old) => old.min,
                None => beside(board, *width),
            };
            let b = Point::new(a.x + width, a.y + height);
            let shape = ShapeKind::Rect { a, b, radius: *radius };
            let new = New::outline(board, shape).map_err(|why| why.to_string())?;
            Ok((vec![new], Rect::around([a, b])))
        }
        Edge::Corners(corners) => {
            let round = Rect::around(corners.iter().copied());
            Ok((lines(board, corners)?, round))
        }
    }
}

fn says(Rect { min, max }: Rect) -> String {
    let at = |p: Point| format!("({}, {})", mm(p.x), mm(p.y));
    let (width, height) = (mm(max.x - min.x), mm(max.y - min.y));
    format!(
        "Drew an outline of {width} by {height}, from {} to {}.",
        at(min),
        at(max)
    )
}

/// The lines of a hole, which has to lie on the board with some of it all round.
fn cut(board: &Board, corners: &[Point]) -> Result<Vec<New>, String> {
    match share_on_board(board, corners) {
        None => Err("The board has no closed outline to cut into. Draw one first.".into()),
        // Cutting through the edge would leave lines that cross, which is no outline.
        Some(share) if share < 1. - 1e-6 || touches(board, corners)? => Err(
            "A cut-out has to lie within the outline, clear of its edge and of other cut-outs. For a notch, draw the \
                 outline with corners_mm."
                .into(),
        ),
        Some(_) => lines(board, corners),
    }
}

/// Whether a line round these corners meets one of the outline there is.
fn touches(board: &Board, corners: &[Point]) -> Result<bool, String> {
    let drawn = |shape: &Shape| drawing(shape, &Placement::default());
    let new = lines(board, corners)?;
    let new = new.iter().filter_map(|new| match new {
        New::Shape(shape) => Some(drawn(shape)),
        _ => None,
    });
    let new = OutlineOf::new(new.flatten().collect());
    let old = pieces(board).into_iter().filter_map(|item| match item {
        Item::Shape(n) => Some(drawn(&board.shapes[n as usize])),
        _ => None,
    });
    Ok(OutlineOf::new(old.flatten().collect()).touches(&new))
}

/// Straight lines round, as the outline tool draws them.
fn lines(board: &Board, corners: &[Point]) -> Result<Vec<New>, String> {
    let ends = corners.iter().zip(corners.iter().cycle().skip(1));
    let line = |(start, end): (&Point, &Point)| ShapeKind::Line {
        start: *start,
        end: *end,
    };
    let new = ends.map(|ends| New::outline(board, line(ends)));
    new.collect::<Result<_, _>>().map_err(|why| why.to_string())
}

/// The box round the board's outline, along the middle of its lines.
pub(crate) fn edge(board: &Board) -> Option<Rect> {
    let lines = pieces(board).into_iter().map(|item| {
        let width = match item {
            Item::Shape(n) => board.shapes[n as usize].width,
            _ => 0,
        };
        body(board, item).grown(-width / 2)
    });
    let edge = around(lines);
    (!edge.is_empty()).then_some(edge)
}

/// The parts whose origin is within the box round the outline.
pub(crate) fn parts_on(board: &Board) -> Option<BTreeSet<usize>> {
    let edge = edge(board)?;
    let is_in = |at: Point| (edge.min.x..=edge.max.x).contains(&at.x) && (edge.min.y..=edge.max.y).contains(&at.y);
    let all = board.footprints.iter().enumerate();
    Some(all.filter(|(_, part)| is_in(part.place.at)).map(|(n, _)| n).collect())
}

fn pieces(board: &Board) -> Vec<Item> {
    let is_edge = |layer: LayerId| {
        board
            .layers
            .get(layer.0 as usize)
            .is_some_and(|layer| layer.kind == LayerKind::Edge)
    };
    let shapes = board.shapes.iter().zip(0..).filter(|(shape, _)| is_edge(shape.layer));
    shapes.map(|(_, n)| Item::Shape(n)).collect()
}

/// The usual corner, or to the right of the parts if those are in the way.
fn beside(board: &Board, width: Nm) -> Point {
    let parts = around((0..board.footprints.len() as u32).map(|n| body(board, Item::Footprint(n))));
    if parts.is_empty() || !Rect::around([CORNER, Point::new(CORNER.x + width, Nm::MAX / 4)]).intersects(&parts) {
        return CORNER;
    }
    Point::new(((parts.max.x + GAP) / MM + 1) * MM, CORNER.y)
}
