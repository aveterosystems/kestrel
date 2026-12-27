//! Putting parts at places.

use std::collections::BTreeSet;

use ecad_edit::{Command, History, Item, Pivot, body};
use ecad_model::{Board, Nm, Point, Rect, Side, mm};
use ecad_rules::limits_in_force;
use serde_json::{Value, json};

use super::{outline, placing::facing};
use crate::{Action, Done, Kind, Run, given::Given, names, words::listed};

/// Where a part goes. What is `None` stays as it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub part: usize,
    pub at: Option<Point>,
    /// In degrees, anticlockwise.
    pub angle: Option<f64>,
    pub side: Option<Side>,
    /// In place of `at` and `angle`.
    pub edge: Option<AtEdge>,
}

/// At an edge of the board, looking out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtEdge {
    /// The way out of the board there, in degrees anticlockwise from the right.
    pub out: f64,
    /// Where the middle of the part is along the edge. `None` for the middle of the edge.
    pub along: Option<Nm>,
}

/// The edges of a board and the ways out of it there.
const EDGES: [(&str, f64); 4] = [("right", 0.), ("top", 90.), ("left", 180.), ("bottom", 270.)];

pub(crate) const KIND: Kind = Kind {
    name: "move_parts",
    about: "Puts parts at places, turned and on a side of the board as you say. Give all parts to move at once. x goes \
            right and y goes down, as read_parts gives them. For a connector give edge instead of an angle: it is turned to \
            look out there and put right at the edge, with y_mm (left, right) or x_mm (top, bottom) for the middle of the \
            part along it, or neither for the middle of the edge. Tracks don't move along: unroute the parts' nets first or \
            tidy_tracks with dangling after. Locked parts stay.",
    takes: || {
        json!({ "parts": { "type": "array", "items": {
            "type": "object",
            "properties": {
                "part": { "type": "string", "description": "Its reference, such as U3." },
                "x_mm": { "type": "number" },
                "y_mm": { "type": "number" },
                "angle": { "type": "number", "description": "In degrees, anticlockwise." },
                "side": { "type": "string", "enum": ["front", "back"] },
                "edge": { "type": "string", "enum": EDGES.map(|(name, _)| name) },
            },
            "required": ["part"],
            "additionalProperties": false,
        } } })
    },
    needs: &["parts"],
    verbs: ("Moving", "Moved", "Couldn't move"),
    object: "parts",
    needs_board: true,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let all = given.given["parts"].as_array().ok_or("parts has to be a list.")?;
    let spots: Result<Vec<Spot>, String> = all.iter().map(|one| spot(one, given.board)).collect();
    let spots = spots?;
    let different: BTreeSet<usize> = spots.iter().map(|spot| spot.part).collect();
    if different.len() < spots.len() {
        return Err("Each part can be in the list once only.".into());
    }
    Ok(Action::MoveParts(spots))
}

fn spot(given: &Value, board: &Board) -> Result<Spot, String> {
    const KNOWN: [&str; 6] = ["part", "x_mm", "y_mm", "angle", "side", "edge"];
    let mut keys = given.as_object().into_iter().flat_map(|all| all.keys());
    if let Some(key) = keys.find(|key| !KNOWN.contains(&key.as_str())) {
        return Err(format!("A part to move has no {key}. It takes {}.", KNOWN.join(", ")));
    }
    let reference = given["part"]
        .as_str()
        .ok_or("Each part to move needs part, its reference.")?;
    let part = names::part(board, reference)?;
    let figure = |key: &str| match &given[key] {
        Value::Null => Ok(None),
        value => match value.as_f64().filter(|figure| figure.abs() < 2000.) {
            Some(figure) => Ok(Some(figure)),
            None => Err(format!("{key} of {reference} has to be a number, and is {value}.")),
        },
    };
    let (x, y, angle) = (figure("x_mm")?, figure("y_mm")?, figure("angle")?);
    let edge = match &given["edge"] {
        Value::Null => None,
        value => Some(at_edge(reference, value, (x, y, angle))?),
    };
    let at = match (x, y) {
        _ if edge.is_some() => None,
        (Some(x), Some(y)) => Some(Point::mm(x, y)),
        (None, None) => None,
        _ => return Err(format!("{reference} needs both x_mm and y_mm, or neither.")),
    };
    let side = match &given["side"] {
        Value::Null => None,
        value => Some(match value.as_str() {
            Some("front") => Side::Top,
            Some("back") => Side::Bottom,
            _ => return Err(format!("side of {reference} has to be front or back, and is {value}.")),
        }),
    };
    Ok(Spot {
        part,
        at,
        angle,
        side,
        edge,
    })
}

fn at_edge(part: &str, edge: &Value, given: (Option<f64>, Option<f64>, Option<f64>)) -> Result<AtEdge, String> {
    let found = EDGES.into_iter().find(|(name, _)| edge.as_str() == Some(*name));
    let (name, out) = found.ok_or_else(|| {
        let all = EDGES.map(|(name, _)| name);
        format!("edge of {part} has to be one of {}, and is {edge}.", all.join(", "))
    })?;
    let (along, other, wrong) = match name {
        "left" | "right" => (given.1, given.0, "x_mm"),
        _ => (given.0, given.1, "y_mm"),
    };
    let wrong = if given.2.is_some() { "angle" } else { wrong };
    if other.is_some() || given.2.is_some() {
        return Err(format!(
            "{part} at the {name} edge gets its {wrong} from that. Leave it out."
        ));
    }
    Ok(AtEdge {
        out,
        along: along.map(mm),
    })
}

pub(crate) fn run(spots: &[Spot], run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let outline = match outline::edge(board) {
        None if spots.iter().any(|spot| spot.edge.is_some()) => {
            return Err("The board has no outline. Draw one with set_outline.".into());
        }
        found => found.unwrap_or_else(|| Rect::around([])),
    };
    let reference = |spot: &Spot| board.footprints[spot.part].reference().to_owned();
    let (locked, free): (Vec<&Spot>, Vec<&Spot>) = spots.iter().partition(|spot| item(spot).is_locked(board));
    let moved_parts: Vec<String> = free.iter().copied().map(reference).collect();
    let mut history = History::new(board.clone());
    let mut commands = Vec::new();
    for spot in free {
        for step in [turned_over, turned, moved] {
            if let Some(command) = step(history.board(), spot, outline) {
                history.apply(&command).map_err(|why| why.to_string())?;
                commands.push(command);
            }
        }
    }
    let mut done = Done::new(commands, format!("Moved {}.", listed(moved_parts, 3)));
    if !locked.is_empty() {
        done.left = vec![format!("Locked: {}", listed(locked.into_iter().map(reference), 30))];
    }
    Ok(done)
}

fn item(spot: &Spot) -> Item {
    Item::Footprint(spot.part as u32)
}

fn turned_over(board: &Board, spot: &Spot, _: Rect) -> Option<Command> {
    let side = spot.side.filter(|side| *side != board.footprints[spot.part].side);
    side.map(|_| Command::TurnOver {
        items: vec![item(spot)],
        about: Pivot::Each,
    })
}

fn turned(board: &Board, spot: &Spot, _: Rect) -> Option<Command> {
    let part = &board.footprints[spot.part];
    let looks_out = |edge: AtEdge| edge.out - facing(board, part).angle;
    let by = (spot.edge.map(looks_out).or(spot.angle)? - part.place.angle).rem_euclid(360.);
    (by != 0.).then(|| Command::Rotate {
        items: vec![item(spot)],
        angle: by,
        about: Pivot::Each,
    })
}

fn moved(board: &Board, spot: &Spot, outline: Rect) -> Option<Command> {
    let at_edge = |edge| place_at(board, spot, edge, outline);
    let by = spot.edge.map(at_edge).or(spot.at)? - board.footprints[spot.part].place.at;
    (by != Point::ZERO).then(|| Command::Move {
        items: vec![item(spot)],
        by,
    })
}

/// Where a part goes that looks out at an edge already.
// shortcut: the box round the outline counts as its edges, until boards with steps or notches need more.
fn place_at(board: &Board, spot: &Spot, edge: AtEdge, outline: Rect) -> Point {
    let part = &board.footprints[spot.part];
    let facing = facing(board, part);
    // What reaches over the edge is drawn so on purpose. Otherwise the pads keep their distance from it.
    let clearance = limits_in_force(&board.limits).edge_clearance.unwrap_or(0);
    let front = match facing.overhang {
        0 => facing.front.max(facing.pads + clearance),
        over => facing.front - over,
    };
    let middle = |area: Rect| Point::new((area.min.x + area.max.x) / 2, (area.min.y + area.max.y) / 2);
    let off = middle(body(board, item(spot))) - part.place.at;
    let along = |usual| edge.along.unwrap_or(usual);
    let centre = middle(outline);
    match edge.out as i32 {
        0 => Point::new(outline.max.x - front, along(centre.y) - off.y),
        90 => Point::new(along(centre.x) - off.x, outline.min.y + front),
        180 => Point::new(outline.min.x + front, along(centre.y) - off.y),
        _ => Point::new(along(centre.x) - off.x, outline.max.y - front),
    }
}
