//! Putting parts at places.

use std::collections::BTreeSet;

use ecad_edit::{Command, History, Item, Pivot};
use ecad_model::{Board, Point, Side};
use serde_json::{Value, json};

use crate::{Action, Done, Kind, Run, given::Given, names, words::listed};

/// Where a part goes. What is `None` stays as it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub part: usize,
    pub at: Option<Point>,
    /// In degrees, anticlockwise.
    pub angle: Option<f64>,
    pub side: Option<Side>,
}

pub(crate) const KIND: Kind = Kind {
    name: "move_parts",
    about: "Puts parts at places, turned and on a side of the board as you say. Give all parts to move at once. x goes \
            right and y goes down, as read_parts gives them. Tracks don't move along: unroute the parts' nets first or \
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
            },
            "required": ["part"],
            "additionalProperties": false,
        } } })
    },
    needs: &["parts"],
    verbs: ("Moving", "Moved", "Couldn't move"),
    object: "parts",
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
    const KNOWN: [&str; 5] = ["part", "x_mm", "y_mm", "angle", "side"];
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
    let at = match (figure("x_mm")?, figure("y_mm")?) {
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
    let angle = figure("angle")?;
    Ok(Spot { part, at, angle, side })
}

pub(crate) fn run(spots: &[Spot], run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let reference = |spot: &Spot| board.footprints[spot.part].reference().to_owned();
    let (locked, free): (Vec<&Spot>, Vec<&Spot>) = spots.iter().partition(|spot| item(spot).is_locked(board));
    let moved_parts: Vec<String> = free.iter().copied().map(reference).collect();
    let mut history = History::new(board.clone());
    let mut commands = Vec::new();
    for spot in free {
        for step in [turned_over, turned, moved] {
            if let Some(command) = step(history.board(), spot) {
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

fn turned_over(board: &Board, spot: &Spot) -> Option<Command> {
    let side = spot.side.filter(|side| *side != board.footprints[spot.part].side);
    side.map(|_| Command::TurnOver {
        items: vec![item(spot)],
        about: Pivot::Each,
    })
}

fn turned(board: &Board, spot: &Spot) -> Option<Command> {
    let by = (spot.angle? - board.footprints[spot.part].place.angle).rem_euclid(360.);
    (by != 0.).then(|| Command::Rotate {
        items: vec![item(spot)],
        angle: by,
        about: Pivot::Each,
    })
}

fn moved(board: &Board, spot: &Spot) -> Option<Command> {
    let by = spot.at? - board.footprints[spot.part].place.at;
    (by != Point::ZERO).then(|| Command::Move {
        items: vec![item(spot)],
        by,
    })
}
