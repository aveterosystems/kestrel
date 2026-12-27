//! Building circuits: parts and what joins them, drawn on a sheet by `ecad_arrange`. Nobody has to say where anything
//! goes.
//!
//! - this file: what it takes, running it and what it says
//! - `parts`: the new parts, out of the libraries
//! - `pins`: pins by their numbers or their names

pub(super) mod parts;
mod pins;

use std::sync::Arc;

use ecad_arrange::{Drawing, Error, Join, NewPart, Pin, Request, arrange};
use ecad_model::{LibraryFootprints, Schematic};
use ecad_nets::Page;
use ecad_parts::Libraries;
use serde_json::{Value, json};

use crate::{
    Action, Done, Kind, Run,
    given::Given,
    kinds::arranging::Arranging,
    names,
    own_faults::of_libraries,
    words::{counted, listed},
};
use pins::Pins;

/// What to draw, with what has to be said of how it was read.
#[derive(Clone, Debug)]
pub struct Circuit {
    request: Request,
    /// The footprints of the new parts, as their libraries have them.
    footprints: LibraryFootprints,
    libraries: Arc<Libraries>,
    sheet: String,
    /// Such as a footprint that was chosen for a part.
    notes: Vec<String>,
}

pub(crate) const KIND: Kind = Kind {
    name: "draw_circuit",
    about: "Builds in the schematic: adds parts, joins pins, or takes pins off their nets first. You say what is \
            joined, and the program draws it. Give a whole piece at once, such as a supply with its capacitors, and \
            give each part its group. Nets named like supplies (GND, +3V3, VBUS) get power symbols. A pin is U1.4 or \
            U1.VIN. A name that several pins have means all of them. Put power:PWR_FLAG on a supply that only a \
            connector feeds.",
    takes: || {
        let pins = |about: &str| json!({ "type": "array", "items": { "type": "string" }, "description": about });
        json!({
            "sheet": { "type": "string", "description": "If there are several." },
            "parts": { "type": "array", "description": "New parts.", "items": {
                "type": "object",
                "properties": {
                    "reference": { "type": "string" },
                    "symbol": { "type": "string", "description": "Its id, such as Device:C." },
                    "value": { "type": "string" },
                    "footprint": { "type": "string", "description": "Leave it out for the usual one." },
                    "fields": { "type": "object", "additionalProperties": { "type": "string" }, "description": "Such as MPN." },
                    "group": { "type": "string", "description": "What it is a part of, such as “3.3 V supply”." },
                },
                "required": ["reference", "symbol"],
            } },
            "nets": { "type": "array", "description": "What to join. A net that is there gets these pins too.", "items": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "If it needs one." },
                    "pins": pins("Such as U1.4 and C1.1."),
                },
                "required": ["pins"],
                "additionalProperties": false,
            } },
            "cut": pins("Pins to take off their nets first."),
            "unused": pins("Pins that stay open on purpose."),
            "redraw": { "type": "array", "items": { "type": "string" }, "description": "Parts on the sheet to draw somewhere better. [\"all\"] arranges the whole sheet." },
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
    let is_only_again = parts.is_empty() && nets.is_empty() && cut.is_empty() && unused.is_empty();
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
        let nothing = "Say what to draw: parts, nets, cut, unused or redraw.";
        return Err(never.map_or(nothing.to_owned(), |never| never + "."));
    }
    notes.extend(never);
    let named = nets.iter().flat_map(|net| &net.pins).chain(&cut).chain(&unused);
    let named = named.map(|pin| &pin.part).chain(&again);
    let sheet = sheet(given, named)?;
    let instance = &given.schematic.instances[sheet];
    let request = Request {
        sheet: instance.sheet as u32,
        power: parts::supplies(given, &nets)?,
        parts,
        nets,
        unused,
        again,
        cut,
    };
    let sheet = instance.name.to_string();
    let mut names: Vec<Arc<str>> = request.parts.iter().filter_map(footprint_of).collect();
    names.sort();
    names.dedup();
    Ok(Action::DrawCircuit(Box::new(Circuit {
        request,
        footprints: given.libraries.footprints(&given.board.layers, &names),
        libraries: given.libraries.clone(),
        sheet,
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
            pins: found,
        });
    }
    Ok(joins)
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
    let drawing = arrange(run.schematic, &circuit.request, watch).map_err(|why| match why {
        Error::Stopped => "Stopped. Nothing was drawn.".to_owned(),
        why => why.to_string(),
    })?;
    let mut done = Done::on_sheets(drawing.commands.clone(), said(circuit, &drawing, run.schematic));
    done.left = circuit.notes.clone();
    done.left.extend(without_names(&circuit.request, &drawing));
    let marked_before = circuit
        .request
        .unused
        .iter()
        .filter(|pin| !drawing.marked.contains(pin));
    done.left.extend(named_pins("Marked as open already", marked_before));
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

/// Names that aren't on the sheet, each with a pin to go by, as asking for such a name again would make another net.
fn without_names(request: &Request, drawing: &Drawing) -> Option<String> {
    let is_left_out = |net: &&Join| net.name.as_ref().is_some_and(|name| drawing.unnamed.contains(name));
    // Flags have no number to be called by.
    let pin = |net: &Join| net.pins.iter().find(|pin| !pin.part.starts_with('#')).cloned();
    let nets = request.nets.iter().filter(is_left_out);
    let all: Vec<String> = nets
        .filter_map(|net| Some(format!("{} (use {})", net.name.as_ref()?, pin(net)?)))
        .collect();
    let what = "Names left off the sheet, as a wire shows the net. To join more to one, give a pin of it";
    (!all.is_empty()).then(|| format!("{what}: {}", listed(all, 30)))
}

/// A sentence with the pins it's about, if there are any.
fn named_pins<'a>(what: &str, pins: impl IntoIterator<Item = &'a Pin>) -> Option<String> {
    let mut pins: Vec<String> = pins.into_iter().map(Pin::to_string).collect();
    pins.sort_by(|a, b| names::by_name(a, b));
    (!pins.is_empty()).then(|| format!("{what}: {}", listed(pins, 30)))
}

/// Such as "Added U1 and C1 to C3 on Supply, and joined 9 pins in 3 nets."
fn said(circuit: &Circuit, drawing: &Drawing, before: &Schematic) -> String {
    let request = &circuit.request;
    let mut did = Vec::new();
    // Flags and supplies are no parts to anyone but the program.
    let mut new: Vec<&str> = drawing.references.iter().map(|(_, name)| &**name).collect();
    new.retain(|name| !name.starts_with('#'));
    new.sort_by(|a, b| names::by_name(a, b));
    if !new.is_empty() {
        did.push(format!("added {}", listed(new, 12)));
    }
    if !request.cut.is_empty() {
        did.push(format!(
            "took off {}",
            listed(request.cut.iter().map(Pin::to_string), 6)
        ));
    }
    let pins: usize = request.nets.iter().map(|net| net.pins.len()).sum();
    if pins > 0 {
        let nets = counted(request.nets.len(), "net");
        did.push(format!("joined {} in {nets}", counted(pins, "pin")));
    }
    if !drawing.marked.is_empty() {
        did.push(format!("marked {} as open", counted(drawing.marked.len(), "pin")));
    }
    if !request.again.is_empty() {
        did.push(format!("redrew {}", listed(&request.again, 6)));
    }
    if did.is_empty() {
        return "Nothing to do.".into();
    }
    let place = match before.instances.len() {
        1 => String::new(),
        _ => format!(" on {}", circuit.sheet),
    };
    let mut words = format!("{}{place}.", listed(did, 5));
    if let Some(first) = words.get(..1).map(str::to_uppercase) {
        words.replace_range(..1, &first);
    }
    words
}
