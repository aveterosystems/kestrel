//! `read_nets`: all that is known of some nets, with what is on them.

use ecad_assist::Tool;
use ecad_model::{NetId, to_mm};
use serde_json::{Value, json};

use super::{
    Answer, Known, given,
    writing::{counted, listed, mm, trimmed},
};

pub(super) fn tool() -> Tool {
    Tool {
        name: "read_nets",
        about: "Everything known of the nets named: the pins on them, their class and its rules, tracks, vias, length, \
                what is still to route, and how much current the tracks carry by IPC-2221.",
        takes: json!({
            "nets": { "type": "array", "items": { "type": "string" }, "description": "Names, such as +3V3 or SDA." },
        }),
        needs: &["nets"],
    }
}

pub(super) fn answer(known: &Known, given: &Value) -> Result<Answer, String> {
    let names = given::names(given, "nets");
    if names.is_empty() {
        return Err("Give the names of the nets, such as +3V3.".to_owned());
    }
    let mut out = vec![];
    for name in &names {
        out.extend(known.nets(name)?.into_iter().map(|net| about(known, net)));
    }
    Ok(Answer::new(out.join("\n\n")))
}

fn about(known: &Known, net: NetId) -> String {
    let (design, facts) = (&known.design, known.design.net(net));
    let mut out = vec![format!("{}: class {}", known.net_name(net), class(known, net))];
    let pins = facts.pins.iter().filter_map(|&(part, pad)| {
        let part = design.board.footprints.get(part)?;
        let pad = part.pads.get(pad)?;
        let name = pad
            .function
            .as_deref()
            .filter(|name| !name.is_empty() && **name != *pad.number);
        let name = name.map_or(String::new(), |name| format!(" ({name})"));
        Some(format!("{}.{}{name}", part.reference(), pad.number))
    });
    out.push(format!("{}: {}", counted(facts.pins.len(), "pin"), listed(pins, 150)));
    if let Some(sheets) = design.facts.sheets_of.get(&net) {
        let sheets = sheets.iter().map(|sheet| design.sheet_name(*sheet));
        out.push(format!("Sheets: {}", listed(sheets, 20)));
    }
    if design.has_board {
        out.extend(copper(known, net));
    }
    out.join("\n")
}

fn class(known: &Known, net: NetId) -> String {
    let board = &known.design.board;
    let class = board
        .nets
        .get(net.0 as usize)
        .and_then(|net| board.classes.get(net.class as usize));
    let Some(class) = class else {
        return known.design.class_name(net);
    };
    let figures = [
        ("clearance", class.clearance),
        ("track width", class.track_width),
        ("via", class.via_size),
    ];
    let figures = figures
        .into_iter()
        .filter_map(|(what, length)| Some(format!("{what} {}", mm(length?))));
    format!("{}, which asks for {}", class.name, listed(figures, 3))
}

fn copper(known: &Known, net: NetId) -> Vec<String> {
    let (design, facts) = (&known.design, known.design.net(net));
    let areas = design
        .board
        .zones
        .iter()
        .filter(|zone| zone.net == net && zone.keepout.is_none())
        .count();
    let mut out = vec![];
    if facts.tracks > 0 {
        let (least, most) = facts.width;
        let layers = facts
            .by_layer
            .iter()
            .zip(&design.facts.copper)
            .filter(|((_, count), _)| *count > 0);
        let layers =
            layers.map(|((long, _), layer)| format!("{} mm on {}", trimmed(long / 1e6, 2), design.layer_name(*layer)));
        out.push(format!(
            "Tracks: {}, {} to {} wide, {}",
            facts.tracks,
            mm(least),
            mm(most),
            listed(layers, 64)
        ));
        if let Some(amps) = facts.amps {
            out.push(format!(
                "The narrowest track carries {} A for a rise of 10 °C, by IPC-2221",
                trimmed(amps, 2)
            ));
        }
    }
    out.push(format!(
        "{}, {}",
        counted(facts.vias, "via"),
        counted(areas, "copper area")
    ));
    if let Some(connections) = &known.connections {
        let long = connections.length_of(net);
        out.push(format!(
            "Routed length {} mm, of which {} mm in vias. Left to route: {}",
            trimmed(to_mm(long.total()), 2),
            trimmed(to_mm(long.vias), 2),
            connections.missing_on(net)
        ));
    }
    out
}
