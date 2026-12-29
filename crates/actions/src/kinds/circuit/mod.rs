//! Building circuits: parts and what joins them, drawn on a sheet by `ecad_arrange`. Nobody has to say where anything
//! goes.
//!
//! - this file: what it takes, running it and what it says
//! - `parts`: the new parts, out of the libraries
//! - `pins`: pins by their numbers or their names
//! - `saying`: what is said once it's drawn
//! - `still_open`: what the whole schematic still lacks after that
//! - `sheet_texts`: the notes of blocks and the title block

pub(super) mod parts;
mod pins;
mod saying;
pub(super) mod sheet_texts;
mod still_open;

use std::sync::Arc;

use ecad_arrange::{Error, Join, NewPart, Request, add_sheet, arrange};
use ecad_edit::schematic::new_sheet_file;
use ecad_model::LibraryFootprints;
use ecad_nets::Page;
use ecad_parts::Libraries;
use serde_json::{Value, json};

use crate::{
    Action, Done, Kind, Run, given::Given, kinds::arranging::Arranging, names, own_faults::of_libraries, words::listed,
};
use pins::Pins;
use saying::{larger_paper, named_pins, said, without_names};
use still_open::still_open;

/// What to draw, with what has to be said of how it was read.
#[derive(Clone, Debug)]
pub struct Circuit {
    request: Request,
    /// The footprints of the new parts, as their libraries have them.
    footprints: LibraryFootprints,
    libraries: Arc<Libraries>,
    sheet: String,
    /// The name of a sheet to add first, and its file.
    new_sheet: Option<(String, Arc<str>)>,
    /// Such as a footprint that was chosen for a part.
    notes: Vec<String>,
}

pub(crate) const KIND: Kind = Kind {
    name: "draw_circuit",
    about: "Builds in the schematic: adds parts, joins pins, or takes pins off their nets first. One block at a time, \
            each part with its group, and each net with a name: the answer says what is still open on all sheets. Nets named like supplies (GND, +3V3, VBUS) get power symbols. A pin is \
            U1.4 or U1.VIN. A name that several pins have means all of them. Put power:PWR_FLAG on a supply that only \
            a connector feeds.",
    takes: || {
        let pins = |about: &str| json!({ "type": "array", "items": { "type": "string" }, "description": about });
        json!({
            "sheet": { "type": "string", "description": "If there are several." },
            "new_sheet": { "type": "boolean", "description": "Adds the sheet first." },
            "parts": { "type": "array", "description": "New parts.", "maxItems": parts::MOST, "items": {
                "type": "object",
                "properties": {
                    "reference": { "type": "string" },
                    "symbol": { "type": "string", "description": "Such as Device:C." },
                    "value": { "type": "string" },
                    "footprint": { "type": "string", "description": "Leave it out for the usual one." },
                    "fields": { "type": "object", "additionalProperties": { "type": "string" }, "description": "Such as MPN." },
                    "group": { "type": "string", "description": "What it is a part of, such as “3.3 V supply”." },
                },
                "required": ["reference", "symbol"],
                "additionalProperties": false,
            } },
            "nets": { "type": "array", "description": "What to join. A net that is there gets these pins too.", "items": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "What it does, such as BUCK_SW or LED_A." },
                    "all_sheets": { "type": "boolean", "description": "Goes on on another sheet. Say so on both." },
                    "pins": pins("Such as U1.4 and C1.1."),
                },
                "required": ["name", "pins"],
                "additionalProperties": false,
            } },
            "notes": { "type": "object", "additionalProperties": { "type": "string" }, "description": "By group. \
                                                                                                       Replaces its \
                                                                                                       note." },
            "title_block": sheet_texts::title_takes(),
            "cut": pins("Pins to take off their nets first."),
            "unused": pins("Pins that stay open on purpose."),
            "redraw": { "type": "array", "items": { "type": "string" }, "description": "Parts to draw somewhere better. [\"all\"] arranges the sheet." },
        })
    },
    needs: &[],
    verbs: ("Drawing", "Drew", "Couldn't draw"),
    object: "the circuit",
    needs_board: false,
    read,
};

/// Stands for every part of a sheet.
const ALL: &str = "all";

fn read(given: &Given) -> Result<Action, String> {
    let (parts, mut notes) = parts::read(given)?;
    let pins = Pins::new(given.schematic, &parts);
    let nets = joins(given, &pins)?;
    let (cut, (unused, never)) = (pins.all(given, "cut")?, pins.unused(given)?);
    let again: Vec<Arc<str>> = given.names("redraw")?.into_iter().map(Into::into).collect();
    let (texts, title) = (sheet_texts::notes(given)?, sheet_texts::title_block(given)?);
    let has_texts = !texts.is_empty() || !title.is_empty();
    let is_only_again = parts.is_empty() && nets.is_empty() && cut.is_empty() && unused.is_empty() && !has_texts;
    if again.iter().any(|name| &**name == ALL) {
        if !is_only_again || again.len() > 1 {
            return Err("redraw \"all\" arranges the whole sheet and goes by itself. Send the rest first.".into());
        }
        let sheet = given.schematic.instances[sheet(given, std::iter::empty())?].sheet as u32;
        return Ok(Action::ArrangeSheet(Arranging { sheet, only: vec![] }));
    }
    for part in &again {
        names::symbols(given.schematic, part)?;
    }
    let never = named_pins("Need no mark, as their symbols say they join nothing", &never);
    if is_only_again && again.is_empty() {
        let nothing = "Say what to draw: parts, nets, notes, title_block, cut, unused or redraw.";
        return Err(never.map_or(nothing.to_owned(), |never| never + "."));
    }
    notes.extend(never);
    let named = nets.iter().flat_map(|net| &net.pins).chain(&cut).chain(&unused);
    let named = named.map(|pin| &pin.part).chain(&again);
    let new_sheet = new_sheet(given)?;
    let (sheet, name) = match &new_sheet {
        Some(new) => (given.schematic.sheets.len(), new.0.clone()),
        None => {
            let instance = &given.schematic.instances[sheet(given, named)?];
            (instance.sheet, instance.name.to_string())
        }
    };
    let request = Request {
        sheet: sheet as u32,
        power: parts::supplies(given, &nets)?,
        parts,
        nets,
        unused,
        again,
        cut,
        notes: texts,
        title,
    };
    let mut names: Vec<Arc<str>> = request.parts.iter().filter_map(footprint_of).collect();
    names.sort();
    names.dedup();
    Ok(Action::DrawCircuit(Box::new(Circuit {
        request,
        footprints: given.libraries.footprints(&given.board.layers, &names),
        libraries: given.libraries.clone(),
        sheet: name,
        new_sheet,
        notes,
    })))
}

fn joins(given: &Given, pins: &Pins) -> Result<Vec<Join>, String> {
    let shape = "nets has to be a list of {\"name\": \"SDA\", \"pins\": [\"U1.4\", \"R1.2\"]}.";
    let all = match &given.given["nets"] {
        Value::Null => return Ok(Vec::new()),
        all => all.as_array().ok_or(shape)?,
    };
    let mut joins: Vec<Join> = Vec::new();
    for net in all {
        let name = net["name"].as_str().map(str::trim).filter(|name| !name.is_empty());
        let mut found = Vec::new();
        for pin in net["pins"].as_array().ok_or(shape)? {
            found.extend(pins.of(pin.as_str().ok_or(shape)?)?);
        }
        if let Some((pin, other)) = found
            .iter()
            .find_map(|pin| Some((pin, joins.iter().find(|net| net.pins.contains(pin))?)))
        {
            let called = |name: Option<&str>| name.map_or("a net without a name".to_owned(), str::to_owned);
            return Err(format!(
                "{pin} is in two nets, {} and {}. That would join them.",
                called(other.name.as_deref()),
                called(name)
            ));
        }
        joins.push(Join {
            name: name.map(Into::into),
            everywhere: net["all_sheets"].as_bool().unwrap_or_default(),
            pins: found,
        });
    }
    Ok(joins)
}

/// The name and the file of a sheet to add, if one is asked for.
fn new_sheet(given: &Given) -> Result<Option<(String, Arc<str>)>, String> {
    if !given.given["new_sheet"].as_bool().unwrap_or_default() {
        return Ok(None);
    }
    let name = given.names("sheet")?.first().map(|name| name.trim());
    let name = name.filter(|name| !name.is_empty() && !name.contains('/'));
    let name = name.ok_or("new_sheet needs sheet, the name of the new one.")?;
    let mut uses = given.schematic.instances.iter();
    if uses.any(|sheet| sheet.name.eq_ignore_ascii_case(name)) {
        return Err(format!(
            "There's a sheet {name} already. Leave out new_sheet to draw on it."
        ));
    }
    let file = new_sheet_file(given.schematic, name, |_| false);
    Ok(Some((name.to_owned(), file)))
}

/// The use of a sheet to draw on: the one named, or that of the parts that are there already, or the first.
fn sheet<'a>(given: &Given, mut parts: impl Iterator<Item = &'a Arc<str>>) -> Result<usize, String> {
    let uses = &given.schematic.instances;
    if uses.is_empty() {
        return Err("There is no schematic. The user has to make a new project first.".into());
    }
    let name_of = |at: usize| Page::new(given.schematic, at).map_or(String::new(), |page| page.path());
    if let Some(name) = given.names("sheet")?.first().map(|name| name.trim_matches('/')) {
        let is_it = |at: &usize| uses[*at].name.eq_ignore_ascii_case(name) || name_of(*at).trim_matches('/') == name;
        return (0..uses.len()).find(is_it).ok_or_else(|| {
            let all = uses.iter().map(|sheet| &*sheet.name);
            format!("There is no sheet {name}. There are {}.", listed(all, 30))
        });
    }
    let of_part = |part: &Arc<str>| {
        let sheet = names::symbols(given.schematic, part).ok()?.first()?.sheet;
        uses.iter().position(|of| of.sheet == sheet as usize)
    };
    Ok(parts.find_map(of_part).unwrap_or(0))
}

pub(crate) fn run(circuit: &Circuit, run: &Run) -> Result<Done, String> {
    let watch = ecad_arrange::Watch {
        stop: run.watch.stop,
        progress: None,
    };
    let say = |why: Error| match why {
        Error::Stopped => "Stopped. Nothing was drawn.".to_owned(),
        why => why.to_string(),
    };
    let (mut commands, with_sheet) = match &circuit.new_sheet {
        Some((name, file)) => add_sheet(run.schematic, name, file).map_err(say)?,
        None => (Vec::new(), run.schematic.clone()),
    };
    let drawing = arrange(&with_sheet, &circuit.request, watch).map_err(say)?;
    commands.extend(drawing.commands.iter().cloned());
    let mut done = Done::on_sheets(commands, said(circuit, &drawing, &with_sheet));
    done.left = circuit.notes.clone();
    done.left.extend(without_names(&circuit.request, &drawing));
    done.left.extend(larger_paper(circuit, &with_sheet, &drawing));
    let marked_before = circuit
        .request
        .unused
        .iter()
        .filter(|pin| !drawing.marked.contains(pin));
    done.left.extend(named_pins("Marked as open already", marked_before));
    done.left.extend(still_open(&drawing.schematic));
    if !drawing.moved.is_empty() {
        done.left
            .push(format!("Drawn again to do so: {}", listed(&drawing.moved, 20)));
    }
    let new = circuit.request.parts.iter();
    let new = new.filter_map(|part| Some((&*part.reference, footprint_of(part)?)));
    let rules = run.world.rules();
    let (board, found) = (run.world.board(), &circuit.footprints);
    done.left
        .extend(of_libraries(rules, board, &circuit.libraries, found, new));
    Ok(done)
}

/// The one it was given, or else that of its symbol.
fn footprint_of(part: &NewPart) -> Option<Arc<str>> {
    let of_symbol = || part.def.properties.iter().find(|field| &*field.name == "Footprint");
    let name = part
        .footprint
        .clone()
        .or_else(|| Some(of_symbol()?.text.text.clone()))?;
    (!name.is_empty()).then_some(name)
}
