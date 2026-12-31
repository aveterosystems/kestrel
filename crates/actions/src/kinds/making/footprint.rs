//! Making a footprint from the sizes of a package, or from the land pattern in its datasheet.

use ecad_make::footprint::{Limits, Made, Package, Style, make, pads_from_table};
use ecad_model::{Pad, PadKind, to_mm};
use ecad_parts::{MadeBody, MadePart, MadeParts};
use serde_json::{Value, json};

use super::{NewPart, check_name, checks, source};
use crate::{
    Action, Kind,
    given::Given,
    words::{counted, listed, trimmed},
};

pub(crate) const KIND: Kind = Kind {
    name: "make_footprint",
    about: "Makes a footprint that no library has. Look at the drawing in the datasheet first. If it has a land \
            pattern, give that: style drawn with pads, or land. Else give body and leads, and IPC-7351 works out the \
            pads. Sizes are mm: 0.4, \"0.35-0.45\" or \"0.4±0.05\". Pairs are x, y.",
    takes: || {
        let text = |about: &str| json!({ "type": "string", "description": about });
        let (size, count) = (json!({}), json!({ "type": "integer" }));
        let pair = json!({ "type": "array", "items": {} });
        json!({
            "style": { "enum": Style::ALL, "description": "lands: LGA grid. holes: through the board. folded: SMA, tantalum." },
            "name": text("Leave it out for KiCad's."),
            "source": text("Document and page of each figure."),
            "pads": text("A line a pad: \"number, x, y, width, height, shape, hole\", from the middle, y down. \
                A slot is 0.6x1.7. A peg hole without copper has no number."),
            "board_edge": { "type": "array", "items": {}, "description": "x, y of the PCB edge straight out from the body's middle, for a connector there: 0, 7.2." },
            "from_below": { "type": "boolean", "description": "pads are of a bottom view." },
            "body": pair,
            "sides": { "type": "array", "items": count, "description": "Leads left, bottom, right, top." },
            "columns": count, "rows": count,
            "pitch": size, "column_pitch": size,
            "span": { "type": "array", "items": {}, "description": "Lead tip to tip." },
            "lead_length": size, "lead_width": size,
            "edge": { "description": "Lead to body edge, no_lead." },
            "missing": { "type": "array", "items": { "type": "string" }, "description": "Places without a lead: 5 or B2." },
            "first": { "type": "integer", "description": "Place of pin 1 if not top left." },
            "clockwise": { "type": "boolean" },
            "around": { "type": "boolean", "description": "Numbered as a DIP." },
            "polarised": { "type": "boolean" },
            "density": { "enum": ["least", "nominal", "most"] },
            "land": { "type": "object", "properties": { "length": size, "width": size, "apart": pair } },
            "exposed": { "type": "object", "properties": { "size": pair, "at": pair, "vias": pair, "hole": size }, "description": "vias: thermal, columns and rows." },
        })
    },
    needs: &["style", "source"],
    verbs: ("Making", "Made", "Couldn't make"),
    object: "a footprint",
    needs_board: false,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let source = source(given)?;
    let package = package(given.given)?;
    let is_drawn = package.style == Style::Drawn;
    let made = make(&package, &Limits::of(&given.board.limits))?;
    check_name(given, &made.name, false)?;
    let tight = checks::footprint(&made.read.footprint, given.board, is_drawn)?;
    // A symbol that was made for it has to fit it still.
    for part in given.libraries.made().all() {
        if let MadeBody::Symbol(symbol, entry) = &part.body
            && *entry.footprint == *MadeParts::id(&made.name)
        {
            checks::pins(symbol, &made.read.footprint).map_err(|why| format!("{} is for it. {why}", part.id()))?;
        }
    }
    let (holes, pads) = pads(&made);
    let said = format!(
        "Made footprint {}, {}.",
        MadeParts::id(&made.name),
        counted(pads.len(), "pad")
    );
    let part = MadePart::footprint(&made.name, made.read, source).map_err(|why| why.to_string())?;
    let notes: Vec<String> = made.notes.into_iter().chain(tight).collect();
    let look = format!(
        "Hold it against the drawing. From above with y down, in mm: {}",
        listed(holes.into_iter().chain(pads), 12)
    );
    Ok(Action::MakePart(Box::new(NewPart {
        left: std::iter::once(look).chain(notes.iter().cloned()).collect(),
        part: MadePart { notes, ..part },
        said,
    })))
}

/// The package as it was given, whose pads are a table.
fn package(given: &Value) -> Result<Package, String> {
    let mut sizes = given.clone();
    let pads = sizes.as_object_mut().and_then(|all| all.remove("pads"));
    let mut package: Package =
        serde_json::from_value(sizes).map_err(|why| format!("Couldn't read the sizes: {why}."))?;
    if let Some(pads) = pads {
        let table = pads
            .as_str()
            .ok_or("pads has to be a text with one pad on each line.")?;
        if package.style != Style::Drawn {
            return Err("pads go with the style drawn. The others work them out from the leads.".into());
        }
        package.pads = pads_from_table(table)?;
    }
    Ok(package)
}

/// The holes without copper, then where each pad is and how large, without the thermal vias in others.
fn pads(made: &Made) -> (Vec<String>, Vec<String>) {
    let figure = |length| trimmed(to_mm(length), 4);
    let all = &made.read.footprint.pads;
    let is_within = |pad: &Pad, other: &Pad| {
        let away = pad.at - other.at;
        pad.number == other.number && 2 * away.x.abs() < other.size.0 && 2 * away.y.abs() < other.size.1
    };
    let is_own =
        |&(at, pad): &(usize, &Pad)| !pad.number.is_empty() && !all[..at].iter().any(|other| is_within(pad, other));
    let across = |(width, height)| format!("{} × {}", figure(width), figure(height));
    let place = |pad: &Pad| format!("{}, {}", figure(pad.at.x), figure(pad.at.y));
    let holes = all.iter().filter(|pad| pad.kind == PadKind::Unplated);
    let holes = holes.map(|pad| format!("hole without copper at {} of {}", place(pad), across(pad.size)));
    let one = all.iter().enumerate().filter(is_own).map(|(_, pad)| {
        let hole = pad
            .drill
            .map_or(String::new(), |hole| format!(" with a hole of {}", across(hole)));
        format!("{} at {} of {}{hole}", pad.number, place(pad), across(pad.size))
    });
    (holes.collect(), one.collect())
}
