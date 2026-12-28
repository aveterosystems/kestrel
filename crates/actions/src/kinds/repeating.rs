//! Laying out parts that are joined in the same way as others are like them: every channel, port or phase as the first.

use std::sync::Arc;

use ecad_edit::{Block, Command, History, Item, Twin};
use ecad_model::Board;
use serde_json::json;

use super::{
    moving::{Spot, put, spots},
    placing::{effect, left_behind},
};
use crate::{
    Action, Done, Kind, Run,
    given::Given,
    names,
    words::{counted, listed},
};

/// Parts that are laid out, and where the same goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Repeating {
    pub parts: Vec<u32>,
    /// One part of each set that is wanted, with its place. Empty for all sets, each about its main part as that is.
    pub to: Vec<Spot>,
}

pub(crate) const KIND: Kind = Kind {
    name: "repeat_layout",
    about: "Lays out circuits that are the same alike, such as channels, ports or phases. Place the parts of one well, \
            then give them here: each other set of the same footprints, joined in the same way, gets that arrangement. \
            Without to, each stays about its largest part. Tracks aren't copied, so do it before routing.",
    takes: || {
        json!({
            "parts": { "type": "array", "items": { "type": "string" }, "description": "All parts of the set that is done." },
            "to": { "type": "array", "description": "One part of each set that is wanted, and where it goes. What stays out is kept.", "items": {
                "type": "object",
                "properties": {
                    "part": { "type": "string" },
                    "x_mm": { "type": "number" },
                    "y_mm": { "type": "number" },
                    "angle": { "type": "number", "description": "Anticlockwise." },
                    "side": { "enum": ["front", "back"] },
                },
                "required": ["part"],
            } },
        })
    },
    needs: &["parts"],
    verbs: ("Repeating", "Repeated", "Couldn't repeat"),
    object: "a layout",
    needs_board: true,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let all = given.given["parts"].as_array().ok_or("parts has to be a list.")?;
    let part = |one: &serde_json::Value| {
        let name = one.as_str().ok_or("parts has to be a list of references.")?;
        names::part(given.board, name).map(|part| part as u32)
    };
    let parts = all.iter().map(part).collect::<Result<Vec<u32>, String>>()?;
    let to = given.given["to"].as_array().map_or(&[][..], |all| all);
    Ok(Action::RepeatLayout(Repeating {
        parts,
        to: spots(to, given.board)?,
    }))
}

pub(crate) fn run(asked: &Repeating, run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let items: Vec<Item> = asked.parts.iter().copied().map(Item::Footprint).collect();
    let block = Block::new(board, &items).ok_or("Name the parts of the set that is laid out.")?;
    let twins = block.twins().map_err(|part| {
        let part = part.map_or("them", |part| board.footprints[part as usize].reference());
        format!("There is no other set like this. Nothing matches {part}, by its footprint and what its pins join.")
    })?;
    let mut history = History::new(board.clone());
    let sets = match asked.to.is_empty() {
        true => vec![(block, twins)],
        false => wanted(board, &block, &twins, &asked.to)?,
    };
    let is_locked = |spot: &&Spot| Item::Footprint(spot.part as u32).is_locked(board);
    if let Some(spot) = asked.to.iter().find(is_locked) {
        return Err(format!("{} is locked.", board.footprints[spot.part].reference()));
    }
    let mut commands = put(&mut history, &asked.to)?;
    let mut locked = Vec::new();
    let mut parts = Vec::new();
    let mut names = Vec::new();
    for (block, twins) in sets {
        parts.extend(twins.iter().flat_map(|twin| &twin.parts).map(|part| *part as usize));
        names.extend(twins.iter().map(|twin| in_words(board, twin)));
        let command = Command::RepeatLayout {
            block: Arc::new(block),
            twins,
        };
        let outcome = history.apply(&command).map_err(|why| why.to_string())?;
        locked.extend(outcome.locked);
        commands.push(command);
    }
    let rules = run.world.rules();
    let (effect, wrong) = effect(rules, &rules.after(history.board()), run.schematic, &parts);
    let said = format!(
        "Laid out {} alike: {}. {effect}",
        counted(names.len(), "set"),
        names.join("; ")
    );
    let mut said = said.trim_end().to_owned();
    said += &left_behind(run, &mut commands, &parts)?;
    let mut done = Done::new(commands, said);
    if !locked.is_empty() {
        let name = |item: &Item| match item {
            Item::Footprint(part) => Some(board.footprints[*part as usize].reference()),
            _ => None,
        };
        let locked = listed(locked.iter().filter_map(name), 30);
        done.left = vec![format!("Locked, so their sets stay as they are: {locked}")];
    }
    done.left.extend(wrong);
    Ok(done)
}

/// The set of each part that has a place, and the block about the part that stands for it there.
fn wanted(board: &Board, block: &Block, twins: &[Twin], to: &[Spot]) -> Result<Vec<(Block, Vec<Twin>)>, String> {
    let mut sets: Vec<(Block, Vec<Twin>)> = Vec::new();
    for spot in to {
        let part = spot.part as u32;
        let is_in = |twin: &&Twin| twin.parts.contains(&part);
        let twin = twins.iter().find(is_in).ok_or_else(|| {
            let found: Vec<String> = twins.iter().map(|twin| in_words(board, twin)).collect();
            format!(
                "{} is in no set like this. These are: {}.",
                board.footprints[spot.part].reference(),
                found.join("; ")
            )
        })?;
        if sets.iter().any(|(_, of)| of[0].parts.contains(&part)) {
            return Err(format!(
                "Give one part of each set in to. {} is one set.",
                in_words(board, twin)
            ));
        }
        let at = twin.parts.iter().position(|one| *one == part).unwrap_or(0);
        let mut parts = twin.parts.clone();
        parts[..=at].rotate_right(1);
        sets.push((block.clone().about(block.parts()[at]), vec![Twin { parts }]));
    }
    Ok(sets)
}

fn in_words(board: &Board, twin: &Twin) -> String {
    listed(
        twin.parts
            .iter()
            .map(|part| board.footprints[*part as usize].reference()),
        6,
    )
}
