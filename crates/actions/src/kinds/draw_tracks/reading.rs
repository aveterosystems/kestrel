//! What tracks were asked for.

use ecad_model::{Board, Point, mm};
use serde_json::Value;

use super::{Drawing, End, Step};
use crate::{given::Given, names};

pub(super) fn read(given: &Given) -> Result<Vec<Drawing>, String> {
    let all = given.given["tracks"].as_array().ok_or("tracks has to be a list.")?;
    if all.is_empty() {
        return Err("There are no tracks in the list.".into());
    }
    all.iter().map(|one| drawing(one, given.board)).collect()
}

fn drawing(given: &Value, board: &Board) -> Result<Drawing, String> {
    const KNOWN: [&str; 4] = ["from", "way", "width_mm", "push"];
    let mut keys = given.as_object().into_iter().flat_map(|all| all.keys());
    if let Some(key) = keys.find(|key| !KNOWN.contains(&key.as_str())) {
        return Err(format!("A track has no {key}. It takes {}.", KNOWN.join(", ")));
    }
    let way = given["way"].as_array().filter(|way| !way.is_empty());
    let way = way.ok_or("Each track needs way, a list of places and layers.")?;
    let width = match &given["width_mm"] {
        Value::Null => None,
        value => match value.as_f64().filter(|width| (0.05..=20.).contains(width)) {
            Some(width) => Some(mm(width)),
            None => return Err(format!("width_mm has to be a number from 0.05 to 20, and is {value}.")),
        },
    };
    Ok(Drawing {
        from: end(&given["from"], board)?,
        way: way.iter().map(|one| step(one, board)).collect::<Result<_, _>>()?,
        width,
        push: given["push"].as_bool().unwrap_or(false),
    })
}

fn step(given: &Value, board: &Board) -> Result<Step, String> {
    match given.as_str() {
        Some("nearest") => Ok(Step::Nearest),
        Some(name) if !name.contains('.') || name.ends_with(".Cu") => names::copper(board, name).map(Step::Layer),
        _ => end(given, board).map(Step::To),
    }
}

/// A pad such as U1.3, or a place.
fn end(given: &Value, board: &Board) -> Result<End, String> {
    if let Some(name) = given.as_str() {
        let (part, number) = name
            .rsplit_once('.')
            .ok_or_else(|| format!("{name} is no pad. Give one such as U1.3."))?;
        let part = names::part(board, part)?;
        let its = board.footprints[part].pads.iter().enumerate();
        let pads: Vec<usize> = its.filter(|(_, pad)| *pad.number == *number).map(|(n, _)| n).collect();
        return match pads.is_empty() {
            true => Err(format!("There is no pad {name}.")),
            false => Ok(End::Pads { part, pads }),
        };
    }
    let place = given.as_array().and_then(|both| match &both[..] {
        [x, y] => Some(Point::mm(x.as_f64()?, y.as_f64()?)),
        _ => None,
    });
    let place = place.filter(|at| at.x.abs().max(at.y.abs()) < mm(2000.));
    place
        .map(End::Place)
        .ok_or_else(|| format!("{given} is no place. Give a pad such as U1.3, or [x, y] in mm."))
}
