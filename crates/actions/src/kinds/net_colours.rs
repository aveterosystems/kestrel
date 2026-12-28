//! Giving nets and net classes the colours they are shown in, on the sheets and on the board.
//!
//! They belong to the nets of the schematic, and the board shows the same ones. So they can be given before anything is
//! on the board.

use std::{collections::BTreeSet, sync::Arc};

use ecad_edit::{Command, NetEdit};
use ecad_model::{ClassSettings, DEFAULT_CLASS};
use ecad_nets::net_short;
use serde_json::{Value, json};

use crate::{Action, Done, Kind, Run, given::Given, names, words::listed};

/// The colour that something gets.
#[derive(Clone, Debug, PartialEq)]
pub struct Colouring {
    pub what: ColouredNets,
    /// As `0xRRGGBB`. `None` takes the colour away.
    pub colour: Option<u32>,
}

/// What a colour is for.
#[derive(Clone, Debug, PartialEq)]
pub enum ColouredNets {
    /// The whole names of nets, each of which gets the colour as its own.
    Nets(Vec<Arc<str>>),
    /// A class, whose nets have the colour unless they have their own.
    Class(Arc<str>),
}

pub(crate) const KIND: Kind = Kind {
    name: "set_net_colours",
    about: "Colours nets on the schematic, which the board takes over. Works before there is a board. A net's own colour \
            goes before that of its class.",
    takes: || {
        json!({ "colours": { "type": "array", "items": {
            "type": "object",
            "properties": {
                "nets": { "type": "array", "items": { "type": "string" } },
                "class": { "type": "string", "description": "In place of nets." },
                "colour": { "type": "string", "description": "Such as #d04a3c, or none." },
            },
            "required": ["colour"],
            "additionalProperties": false,
        } } })
    },
    needs: &["colours"],
    verbs: ("Setting", "Set", "Couldn't set"),
    object: "net colours",
    needs_board: false,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let all = given.given["colours"].as_array().filter(|all| !all.is_empty());
    let all = all.ok_or("colours has to be a list, such as [{\"nets\": [\"GND\"], \"colour\": \"#808080\"}].")?;
    // shortcut: the project's nets are saved with its board file, even an empty one. Save them without it once projects
    // of only a schematic matter.
    if given.board.layers.is_empty() {
        return Err("The project has no board file, and colours are saved along with it. Leave them out.".to_owned());
    }
    let nets = names::all_nets(given.board, given.schematic);
    let read: Result<Vec<Colouring>, String> = all.iter().map(|one| colouring(given, &nets, one)).collect();
    read.map(Action::SetNetColours)
}

fn colouring(given: &Given, all: &BTreeSet<Arc<str>>, one: &Value) -> Result<Colouring, String> {
    let entry = Given { given: one, ..*given };
    let (names, class) = (entry.names("nets")?, one["class"].as_str());
    let what = match (names.is_empty(), class) {
        (false, None) => {
            let nets: Result<Vec<_>, String> = names.iter().map(|name| names::whole_names(all, name)).collect();
            ColouredNets::Nets(nets?.concat())
        }
        (true, Some(class)) => ColouredNets::Class(known_class(given, class)?),
        _ => return Err("Each colour takes nets or a class, one of the two.".to_owned()),
    };
    Ok(Colouring {
        what,
        colour: colour(&one["colour"])?,
    })
}

fn known_class(given: &Given, name: &str) -> Result<Arc<str>, String> {
    if name == DEFAULT_CLASS {
        return Err("The default class has no colour. Give its nets one.".to_owned());
    }
    let settings = &given.board.net_settings;
    if let Some(class) = settings.class(name) {
        return Ok(class.values.name.clone());
    }
    let others = settings.classes.iter().skip(1).map(|class| &class.values.name);
    let others: Vec<String> = others.map(ToString::to_string).collect();
    Err(match others.is_empty() {
        true => format!("There is no net class {name}. Make it with set_net_class."),
        false => format!("There is no net class {name}. There are {}.", listed(others, 20)),
    })
}

/// A colour as `#rrggbb`, or nothing for none.
fn colour(given: &Value) -> Result<Option<u32>, String> {
    let text = given.as_str().unwrap_or_default().trim();
    if text == "none" {
        return Ok(None);
    }
    let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6);
    let digits = digits.filter(|digits| digits.chars().all(|digit| digit.is_ascii_hexdigit()));
    let colour = digits.and_then(|digits| u32::from_str_radix(digits, 16).ok());
    colour
        .map(Some)
        .ok_or_else(|| format!("colour has to be such as #d04a3c, or none, and is {given}."))
}

pub(crate) fn run(all: &[Colouring], run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    // Classes by name, as one may be given its colour twice, and the last one counts.
    let mut classes: Vec<ClassSettings> = Vec::new();
    let (mut edits, mut said) = (Vec::new(), Vec::new());
    for one in all {
        let name = match &one.what {
            ColouredNets::Nets(nets) => {
                edits.push(NetEdit::Colour {
                    nets: nets.clone(),
                    colour: one.colour,
                });
                listed(nets.iter().map(|net| net_short(net)), 8)
            }
            ColouredNets::Class(name) => {
                let class = board.net_settings.class(name).ok_or("The net class is gone.")?;
                classes.retain(|other| other.id != class.id);
                classes.push(ClassSettings {
                    board_colour: one.colour,
                    sheet_colour: one.colour,
                    ..class.clone()
                });
                format!("class {name}")
            }
        };
        said.push(match one.colour {
            Some(colour) => format!("{name} #{colour:06x}"),
            None => format!("{name} none"),
        });
    }
    edits.extend(classes.into_iter().map(|class| NetEdit::Class(Box::new(class))));
    let said = format!("Colours: {}.", said.join("; "));
    Ok(Done::new(edits.into_iter().map(Command::Nets), said))
}
