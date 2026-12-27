//! `read_nets`: all that is known of some nets, with what is on them.

use ecad_assist::{StepWords, Tool};
use ecad_model::{NetId, to_mm};
use ecad_rules::{Constraint, Rules};
use serde_json::{Value, json};

use super::{
    Answer, Known, given,
    steps::named,
    writing::{counted, listed, mm, trimmed},
};
use crate::{checks::strokes_of, net_rules::in_sentence};

pub(super) fn tool() -> Tool {
    Tool {
        name: "read_nets",
        about: "Everything known of the nets named: the pins on them, their class, the rules that count for them, tracks, vias, length, \
                what is still to route, and how much current the tracks carry by IPC-2221.",
        takes: json!({
            "nets": { "type": "array", "items": { "type": "string" }, "description": "Names, such as +3V3 or SDA." },
        }),
        needs: &["nets"],
        changes: false,
        words: StepWords {
            running: "Reading",
            done: "Read",
            failed: "Couldn't read",
            what: |given| named(given, "nets", "nets"),
        },
    }
}

pub(super) fn answer(known: &Known, given: &Value) -> Result<Answer, String> {
    let names = given::names(given, "nets");
    if names.is_empty() {
        return Err("Give the names of the nets, such as +3V3.".to_owned());
    }
    let board = &known.design.board;
    let settings = known.design.demands.board.as_ref().ok();
    let rules = settings.map(|settings| Rules::new(board, settings, strokes_of));
    let mut out = vec![];
    for name in &names {
        out.extend(
            known
                .nets(name)?
                .into_iter()
                .map(|net| about(known, rules.as_ref(), net)),
        );
    }
    Ok(Answer::new(out.join("\n\n")))
}

fn about(known: &Known, rules: Option<&Rules>, net: NetId) -> String {
    let (design, facts) = (&known.design, known.design.net(net));
    let mut out = vec![format!("{}: class {}", known.net_name(net), design.class_name(net))];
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
    out.extend(rules.map(|rules| asked(rules, net)));
    if design.has_board {
        out.extend(copper(known, net));
    }
    out.join("\n")
}

/// What counts for new copper on the net, each figure with who decides it.
fn asked(rules: &Rules, net: NetId) -> String {
    let kinds = [
        ("track width", Constraint::TrackWidth),
        ("clearance", Constraint::Clearance),
        ("via", Constraint::ViaDiameter),
        ("via hole", Constraint::HoleSize),
        ("length", Constraint::Length),
    ];
    let one = |(what, constraint)| {
        let found = rules.in_force(net, constraint, None);
        let parts = [("min", found.min), ("usual", found.usual), ("max", found.max)];
        let parts: Vec<String> = parts
            .into_iter()
            .filter_map(|(which, part)| {
                part.map(|(length, origin)| format!("{which} {} ({})", mm(length), in_sentence(&origin)))
            })
            .collect();
        (!parts.is_empty()).then(|| format!("{what} {}", parts.join(", ")))
    };
    let all: Vec<String> = kinds.into_iter().filter_map(one).collect();
    match all.is_empty() {
        true => "No rules for it".to_owned(),
        false => format!("Rules: {}", all.join("; ")),
    }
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
