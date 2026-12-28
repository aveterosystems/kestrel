//! Making a hierarchy of the sheets of a project: the first one as a block diagram of the others, and a cover.

use std::sync::Arc;

use ecad_arrange::{BlockDiagram, BlockKind, COVER, Cover, DrawnDiagram, block_diagram, first_sheet_parts};
use ecad_edit::{Command, NetEdit};
use ecad_model::{Board, NetClasses, Schematic};
use serde_json::{Value, json};

use super::circuit::sheet_texts;
use crate::{Action, Done, Kind, Run, given::Given, words::listed};

pub(crate) const KIND: Kind = Kind {
    name: "draw_block_diagram",
    about: "Makes the first sheet a block diagram of the others, with the signals between them through sheet pins. Call \
            it once the sheets are drawn, and again after new sheets or all_sheets nets. The cover is page 1 and lists \
            the sheets.",
    takes: || {
        json!({
            "about": { "type": "object", "additionalProperties": { "type": "string" },
                       "description": "By sheet: what it does, in up to 12 words." },
            "kinds": { "type": "object", "additionalProperties": { "enum": BlockKind::ALL.map(|(word, _)| word) },
                       "description": "By sheet: the colour of its box." },
            "cover": { "type": "object", "properties": {
                "about": { "type": "string", "description": "What the board does, in 2 or 3 sentences." },
                "figures": { "type": "array", "items": { "type": "string" }, "description": "Such as “Supply: USB-C, 5 V, 3 A”." },
            }, "required": ["about"], "additionalProperties": false },
            "title_block": sheet_texts::title_takes(),
            "first_sheet": { "type": "string", "description": "New sheet for parts that stand on the first." },
        })
    },
    needs: &["about"],
    verbs: ("Drawing", "Drew", "Couldn't draw"),
    object: "the block diagram",
    needs_board: false,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let cover = match &given.given["cover"] {
        Value::Null => None,
        cover => Some(read_cover(cover)?),
    };
    let lower_to: Option<Arc<str>> = given.names("first_sheet")?.first().map(|name| name.trim().into());
    let parts = first_sheet_parts(given.schematic);
    if lower_to.is_none() && !parts.is_empty() {
        return Err(format!(
            "The first sheet has parts on it: {}. Give first_sheet, the name of a sheet that they go to.",
            listed(parts, 8)
        ));
    }
    let about = sheet_texts::by_name(given, "about", "such as {\"Power\": \"5 V to 3.3 V, 2 A\"}")?;
    let kinds = kinds(given)?;
    let is_known = |name: &str| {
        let mut sheets = given.schematic.instances.iter().filter(|one| one.parent == Some(0));
        sheets.any(|one| one.name.eq_ignore_ascii_case(name))
            || lower_to.as_ref().is_some_and(|own| own.eq_ignore_ascii_case(name))
    };
    let mut named = about.iter().map(|one| &one.0).chain(kinds.iter().map(|one| &one.0));
    if let Some(name) = named.find(|name| !is_known(name)) {
        let all = given.schematic.instances.iter().filter(|one| one.parent == Some(0));
        return Err(format!(
            "There is no sheet {name} on the first one. There are {}.",
            listed(all.map(|one| &one.name), 30)
        ));
    }
    Ok(Action::DrawBlockDiagram(Box::new(BlockDiagram {
        about,
        kinds,
        cover,
        lower_to,
        title: sheet_texts::title_block(given)?,
    })))
}

fn kinds(given: &Given) -> Result<Vec<(Arc<str>, BlockKind)>, String> {
    let known = listed(BlockKind::ALL.map(|(word, _)| word), BlockKind::ALL.len());
    let kind = |(sheet, word): (Arc<str>, Arc<str>)| {
        let kind = BlockKind::ALL.iter().find(|(known, _)| **known == *word);
        let kind = kind.ok_or_else(|| format!("{sheet} can't be of the kind {word}. The kinds are {known}."))?;
        Ok((sheet, kind.1))
    };
    let kinds = sheet_texts::by_name(given, "kinds", "such as {\"Power\": \"power\"}")?;
    kinds.into_iter().map(kind).collect()
}

fn read_cover(cover: &Value) -> Result<Cover, String> {
    let shape = "cover takes about, a text, and figures, such as [\"Supply: USB-C, 5 V, 3 A\"].";
    let figures = match &cover["figures"] {
        Value::Null => &[][..],
        figures => figures.as_array().ok_or(shape)?,
    };
    let figure = |one: &Value| {
        let (label, value) = one.as_str()?.split_once(':')?;
        Some((Arc::from(label.trim()), Arc::from(value.trim())))
    };
    let figures: Option<Vec<_>> = figures.iter().map(figure).collect();
    Ok(Cover {
        about: cover["about"].as_str().ok_or(shape)?.into(),
        figures: figures.ok_or(shape)?,
    })
}

pub(crate) fn run(wanted: &BlockDiagram, run: &Run) -> Result<Done, String> {
    let drawn = block_diagram(run.schematic, wanted).map_err(|why| why.to_string())?;
    let mut done = Done::on_sheets(drawn.commands.clone(), said(&drawn));
    done.commands = carried(run.world.board(), &drawn.renamed);
    done.left = left(&drawn);
    Ok(done)
}

fn said(drawn: &DrawnDiagram) -> String {
    let sheets = drawn.schematic.instances.iter().filter(|one| one.parent == Some(0));
    let (covers, sheets): (Vec<_>, Vec<_>) = sheets.partition(|one| *one.name == *COVER);
    let cover = if covers.is_empty() { "" } else { " and the cover" };
    let signals = match drawn.signals.len() {
        0 => "No signals go between them.".to_owned(),
        _ => format!("Between them: {}.", listed(&drawn.signals, 40)),
    };
    format!("Drew the block diagram of {} sheets{cover}. {signals}", sheets.len())
}

fn left(drawn: &DrawnDiagram) -> Vec<String> {
    let mut left = Vec::new();
    if !drawn.joined.is_empty() {
        left.push(format!("Joined now by their names: {}", listed(&drawn.joined, 20)));
    }
    if !drawn.by_name.is_empty() {
        left.push(format!(
            "Joined by labels on the diagram, as their boxes aren't side by side: {}",
            listed(&drawn.by_name, 20)
        ));
    }
    let grey = without_colour(&drawn.schematic);
    if !grey.is_empty() {
        left.push(format!("Boxes without a colour yet, for kinds: {}", listed(grey, 20)));
    }
    let silent = silent(&drawn.schematic);
    if !silent.is_empty() {
        left.push(format!("Boxes that say nothing yet, for about: {}", listed(silent, 20)));
    }
    if !drawn.renamed.is_empty() {
        let names = drawn.renamed.iter().map(|(was, is)| format!("{was} is {is}"));
        left.push(format!(
            "Nets with other whole names now, for update_board if there is a board: {}",
            listed(names, 8)
        ));
    }
    left
}

/// The sheets whose box doesn't say what they do.
fn silent(schematic: &Schematic) -> Vec<Arc<str>> {
    let uses = schematic.instances.iter().enumerate();
    let boxes = uses.filter(|(_, one)| one.parent == Some(0) && *one.name != *COVER);
    let silent = boxes.filter(|(n, _)| ecad_arrange::said_of_sheet(schematic, *n).is_empty());
    silent.map(|(_, one)| one.name.clone()).collect()
}

fn without_colour(schematic: &Schematic) -> Vec<Arc<str>> {
    let boxes = schematic.sheets[schematic.instances[0].sheet].children.iter();
    let grey = boxes.filter(|one| one.fill.is_none());
    grey.map(|one| one.name.clone()).collect()
}

/// Lets nets with new names keep the colours and the classes that they had by their old ones.
fn carried(board: &Board, renamed: &[(Arc<str>, Arc<str>)]) -> Vec<Command> {
    let settings = &board.net_settings;
    let classes = NetClasses::new(settings.clone());
    let mut edits = Vec::new();
    for (was, is) in renamed {
        if let Some(colour) = settings.colours.get(was).filter(|_| !settings.colours.contains_key(is)) {
            edits.push(NetEdit::Colour {
                nets: vec![is.clone()],
                colour: Some(*colour),
            });
        }
        let first = |net: &str| classes.members_of(net).first().map(|member| member.class.clone());
        if let (Some(class), None) = (first(was), first(is)) {
            edits.push(NetEdit::Move {
                nets: vec![is.clone()],
                class,
            });
        }
    }
    edits.into_iter().map(Command::Nets).collect()
}
