//! Drawing the outline of the board.

use ecad_edit::{Command, Item, New, around, body};
use ecad_model::{Board, LayerId, LayerKind, MM, Nm, Point, Rect, ShapeKind};
use serde_json::json;

use crate::{Action, Done, Kind, Run, following::follow, given::Given, words::mm};

/// A rectangle, rounded if `radius` is above zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outline {
    pub width: Nm,
    pub height: Nm,
    pub radius: Nm,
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
    about: "Draws the outline of the board as a rectangle, in place of the one it has. The top left corner stays where \
            it is, and the answer says where that is. Copper areas that reach the edge go along with it.",
    takes: || {
        json!({
            "width_mm": { "type": "number" },
            "height_mm": { "type": "number" },
            "radius_mm": { "type": "number", "description": "Of the corners. Default 0." },
        })
    },
    needs: &["width_mm", "height_mm"],
    verbs: ("Drawing", "Drew", "Couldn't draw"),
    object: "the outline",
    needs_board: false,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let side = |key| given.length(key, 0, 3.0..=1000.0);
    let (width, height) = (side("width_mm")?, side("height_mm")?);
    let radius = given.length("radius_mm", 0, 0.0..=500.0)?;
    if radius * 2 > width.min(height) {
        return Err("radius_mm is more than half the shorter side.".into());
    }
    Ok(Action::SetOutline(Outline { width, height, radius }))
}

pub(crate) fn run(outline: &Outline, run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let old = pieces(board);
    let before = edge(board);
    let a = match before {
        Some(old) => old.min,
        None => beside(board, outline.width),
    };
    let b = Point::new(a.x + outline.width, a.y + outline.height);
    let shape = ShapeKind::Rect {
        a,
        b,
        radius: outline.radius,
    };
    let new = New::outline(board, shape).map_err(|why| why.to_string())?;
    let gone = (!old.is_empty()).then_some(Command::Delete { items: old });
    let at = |p: Point| format!("({}, {})", mm(p.x), mm(p.y));
    let follow = before.and_then(|from| follow(board, from, Rect { min: a, max: b }));
    let areas = follow.as_ref().map_or(String::new(), |(_, count)| match count {
        1 => " The copper area at its edge goes along.".into(),
        count => format!(" The {count} copper areas at its edge go along."),
    });
    let said = format!(
        "Drew an outline of {} by {}, from {} to {}.{areas}",
        mm(outline.width),
        mm(outline.height),
        at(a),
        at(b)
    );
    let follow = follow.map(|(command, _)| command);
    let commands = follow.into_iter().chain(gone).chain([Command::Add(vec![new])]);
    Ok(Done::new(commands, said))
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
