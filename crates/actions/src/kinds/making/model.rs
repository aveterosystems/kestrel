//! Making the 3D model of a footprint from the sizes in its drawing: one that was made, one of the project's library, or
//! one of another library, of which the project then gets a copy with the model.

use std::sync::Arc;

use ecad_edit::{
    Command, Item, Setting,
    schematic::{self, FieldSetting, SheetItem},
};
use ecad_kicad::{parse_footprint, write_footprint};
use ecad_make::body::{Body, Built, Origin, check, facts, picture, step};
use ecad_model::{Board, LibraryFootprint, Model3d, Schematic};
use ecad_parts::{MadeModel, MadePart, MadeParts, plain_layers};
use serde_json::json;

use super::symbol::footprint;
use crate::{
    Action, Done, Kind, Run,
    given::Given,
    words::{listed, trimmed},
};

pub(crate) const KIND: Kind = Kind {
    name: "make_model",
    about: "Makes the 3D model of a footprint from the sizes in its drawing, and shows it from four sides to hold \
            against that drawing. It's refused, with figures, where it doesn't fit the pads, the drawn body, the \
            courtyard or the totals. Call it again to correct it, and without lines first to learn the places of the \
            pads and the body.",
    takes: || {
        json!({
            "footprint": { "type": "string", "description": "Library and name." },
            "lines": { "type": "string", "description": LINES },
        })
    },
    needs: &["footprint"],
    verbs: ("Modelling", "Modelled", "Couldn't model"),
    object: "a part in 3D",
    needs_board: false,
    read,
};

/// How a body is written, for the agent.
const LINES: &str = "One thing a line, in mm from the footprint's origin: x right, y down, z up from the board. at is \
the middle in x and y and the lowest z; size is along x, y, z.
[1] X datasheet, page 3
[2] assumed: why
total 29,12.7,15.7±0.1 [1]
box black at 0,0,0.3 size 29,12.7,15.4 round 0.4[2] corners 1 [1]
cut cylinder along x at 0,0,4 size 30,2,2 [1]
outline white at 0,0,2 long 5 points 0,0 4,0 0,3 [1]
cylinder metal at 0,0,5 size 2,2,1 chamfer 0.2 times 4 by 2.54,0,0 [1]
pins metal straight size 0.8,0.4 below 3.5 up 1 pads 1-4 [1]
total is the greatest x, y and height above the board, leads too. A [n] behind a size is for it, one at the end for the \
line. cut goes into the solid above it. Points of an outline are x,y, or along x y,z, or along y x,z. Colours: black grey \
white beige brown red orange yellow green blue metal gold copper clear. Other pins: gull or j (size width,thickness out \
z foot l span tip to tip), flat (size width,length,thickness span), none (pads without a pin). over bottom: goes over \
the board's edge there. differs why: the footprint draws the body otherwise.";

/// What comes of asking for a model.
#[derive(Clone, Debug)]
pub enum Modelling {
    /// What the footprint asks of one, as nothing was described yet.
    Facts(String),
    Made(Box<NewModel>),
}

/// A model that was made and found right.
#[derive(Clone, Debug)]
pub struct NewModel {
    part: MadePart,
    /// The footprint it was asked for, which parts have until now.
    was: Arc<str>,
    models: Vec<Model3d>,
    picture: Vec<u8>,
    said: String,
    left: Vec<String>,
}

fn read(given: &Given) -> Result<Action, String> {
    let text = |key: &str| given.given[key].as_str().map(str::trim).unwrap_or_default();
    let was = text("footprint");
    let held = footprint(given, was)?;
    let layers = plain_layers();
    if text("lines").is_empty() {
        return Ok(Action::MakeModel(Modelling::Facts(facts(&held.footprint, &layers))));
    }
    let body = Body::read(text("lines"))?;
    let built = Built::of(&body, &held.footprint)?;
    let checked = check(&body, &built, &held.footprint, &layers).map_err(|wrong| wrong.join("\n"))?;
    let name = was.rsplit(':').next().unwrap_or(was);
    let known = body
        .sources
        .iter()
        .filter(|origin| !matches!(origin, Origin::Assumed(_)));
    let known: Vec<String> = known.map(ToString::to_string).collect();
    let (part, models) = part(given, was, name, &held, &known.join("; "))?;
    let file = step(&body, &built, name, MadeParts::LIBRARY);
    let model = MadeModel {
        path: MadeParts::model_path(name).into(),
        file: file.into_bytes().into(),
        lines: body.to_string(),
    };
    let picture = picture(&built, &held.footprint)?;
    let totals = checked
        .totals
        .iter()
        .map(|(size, is)| format!("{} of {size}", trimmed(*is, 2)));
    let said = format!("Made a 3D model for {}, {} mm.", MadeParts::id(name), listed(totals, 3));
    let look = format!(
        "The picture shows the front and the right side above, the top and a view at an angle below, each {} mm wide. \
         Hold it against the drawing.",
        trimmed(picture.width, 1)
    );
    let copied = (*was != *MadeParts::id(name))
        .then(|| format!("New parts have to take {} in place of {was}.", MadeParts::id(name)));
    let assumed = body
        .sources
        .iter()
        .filter(|origin| matches!(origin, Origin::Assumed(_)));
    let notes = checked
        .notes
        .into_iter()
        .chain(assumed.map(|origin| capital(&origin.to_string())));
    Ok(Action::MakeModel(Modelling::Made(Box::new(NewModel {
        part: MadePart {
            model: Some(Arc::new(model)),
            ..part
        },
        was: was.into(),
        models,
        picture: picture.png,
        said,
        left: std::iter::once(look).chain(copied).chain(notes).collect(),
    }))))
}

/// The footprint with the model linked, under its name in the project's library. `source` is where the sizes are from.
fn part(
    given: &Given,
    was: &str,
    name: &str,
    held: &LibraryFootprint,
    source: &str,
) -> Result<(MadePart, Vec<Model3d>), String> {
    let id = MadeParts::id(name);
    let made = given.libraries.made().find(&id, false);
    let is_there = given.libraries.search().index.find_footprint(&id).is_some();
    if *was != *id && is_there {
        return Err(format!("The project has {id} already. Make the model for that one."));
    }
    let model = Model3d {
        path: MadeParts::model_path(name).into(),
        visible: true,
        opacity: 1.0,
        offset: [0.0; 3],
        scale: [1.0; 3],
        rotate: [0.0; 3],
    };
    let mut linked = held.footprint.clone();
    linked.models = vec![model];
    linked.library = name.into();
    let layers = plain_layers();
    let wrong = |why: ecad_kicad::Error| format!("Couldn't link the model: {why}");
    let text = write_footprint(&held.text, &layers, &linked).map_err(wrong)?;
    let read = parse_footprint(text.into_bytes(), name.as_ref(), &layers).map_err(wrong)?;
    let part = MadePart::footprint(name, read, source).map_err(wrong)?;
    // What was made before keeps what there is to know of it.
    let (source, notes) = match made {
        Some(made) => (made.source.clone(), made.notes.clone()),
        None if *was == *id => (part.source, vec!["Its 3D model is new.".to_owned()]),
        None => (part.source, vec![format!("A copy of {was} with a 3D model.")]),
    };
    let replaces = match made {
        Some(made) => made.replaces,
        None => is_there,
    };
    let part = MadePart {
        source,
        notes,
        replaces,
        ..part
    };
    Ok((part, linked.models))
}

pub(crate) fn run(what: &Modelling, run: &Run) -> Result<Done, String> {
    let new = match what {
        Modelling::Facts(facts) => return Ok(Done::new([], facts.clone())),
        Modelling::Made(new) => new,
    };
    let id: Arc<str> = new.part.id().into();
    let (board, schematic) = (run.world.board(), run.schematic);
    let parts = on_board(board, &new.was);
    let to = Setting::Models(id.clone(), new.models.clone());
    let commands = match parts.is_empty() {
        true => vec![],
        false => vec![Command::Set { items: parts, to }],
    };
    let symbols = if id == new.was {
        vec![]
    } else {
        on_sheets(schematic, &new.was)
    };
    let to = schematic::Setting::Field {
        name: "Footprint".into(),
        to: FieldSetting::Value(id),
    };
    let on_sheets = match symbols.is_empty() {
        true => vec![],
        false => vec![schematic::Command::Set { items: symbols, to }],
    };
    Ok(Done {
        commands,
        on_sheets,
        made: vec![new.part.clone()],
        said: new.said.clone(),
        left: new.left.clone(),
        pictures: vec![new.picture.clone()],
        ..Done::default()
    })
}

/// The parts that have a footprint.
fn on_board(board: &Board, id: &str) -> Vec<Item> {
    let parts = board.footprints.iter().enumerate();
    let of_it = parts.filter(|(_, part)| *part.library == *id);
    of_it.map(|(n, _)| Item::Footprint(n as u32)).collect()
}

/// The symbols that ask for a footprint.
fn on_sheets(schematic: &Schematic, id: &str) -> Vec<SheetItem> {
    let sheets = schematic.sheets.iter().enumerate();
    let symbols = sheets.flat_map(|(sheet, of)| {
        let all = of.symbols.iter().enumerate();
        let asks = all.filter(|(_, symbol)| ecad_nets::property(&symbol.properties, "Footprint") == Some(id));
        asks.map(move |(n, _)| SheetItem {
            sheet: sheet as u32,
            item: ecad_nets::Item::Symbol(n as u32),
        })
    });
    symbols.collect()
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|letter| letter.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}
