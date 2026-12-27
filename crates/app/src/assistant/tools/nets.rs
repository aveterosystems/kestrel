//! `read_nets`: all that is known of some nets, with what is on them.

use std::collections::BTreeSet;

use ecad_assist::{StepWords, Tool};
use ecad_model::{NetId, Nm, Rect, Track, TrackShape, Zone, to_mm};
use ecad_nets::{Item, Page, pins, stacked};
use ecad_rules::{Constraint, Rules};
use serde_json::{Value, json};

use super::{
    Answer, Known, given,
    steps::named,
    writing::{counted, listed, mm, trimmed},
};
use crate::{
    checks::strokes_of,
    design::names::{by_name, length},
    net_rules::in_sentence,
};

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
    let pads = facts.pins.iter().filter_map(|&(part, pad)| {
        let part = design.board.footprints.get(part)?;
        let pad = part.pads.get(pad)?;
        Some(pin(
            part.reference(),
            &pad.number,
            pad.function.as_deref().unwrap_or(""),
        ))
    });
    let on_board: BTreeSet<Pin> = pads.collect();
    // The schematic says what the net joins, and the board follows once it is updated.
    let drawn = drawn(known, net).unwrap_or_else(|| on_board.clone());
    let words = |pins: &mut dyn Iterator<Item = &Pin>| {
        let mut pins: Vec<&Pin> = pins.collect();
        pins.sort_by(|a, b| by_name(&a.0, &b.0));
        listed(pins.iter().map(|pin| &pin.1), 150)
    };
    out.push(format!("{}: {}", counted(drawn.len(), "pin"), words(&mut drawn.iter())));
    if design.has_board && drawn != on_board {
        let missing = words(&mut drawn.difference(&on_board));
        let extra = words(&mut on_board.difference(&drawn));
        out.push(format!(
            "The board isn't updated yet. It lacks {missing} and has {extra} besides."
        ));
    }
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

/// A pin of a part, with what is said of it.
type Pin = (String, String);

fn pin(part: &str, number: &str, name: &str) -> Pin {
    let is_named = !matches!(name, "" | "~") && name != number;
    let said = if is_named { format!(" ({name})") } else { String::new() };
    (format!("{part}.{number}"), format!("{part}.{number}{said}"))
}

/// The pins that the schematic joins with a net. `None` if it has no such net.
fn drawn(known: &Known, net: NetId) -> Option<BTreeSet<Pin>> {
    let design = &known.design;
    let net = design.nets.named(&known.whole_name(net))?;
    let mut all = BTreeSet::new();
    for &(at, item) in design.nets.items(net) {
        let (Item::Pin(symbol, at_pin), Some(page)) = (item, Page::new(&design.schematic, at as usize)) else {
            continue;
        };
        let Some(symbol) = page.sheet().symbols.get(symbol as usize) else {
            continue;
        };
        let (part, unit) = (page.reference(symbol), page.unit(symbol));
        let Some(found) = pins(page.sheet(), symbol, unit).nth(at_pin as usize) else {
            continue;
        };
        if !part.starts_with('#') {
            let numbers = stacked(&found.number).unwrap_or_else(|| vec![found.number.to_string()]);
            all.extend(numbers.iter().map(|number| pin(part, number, &found.name)));
        }
    }
    Some(all)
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

/// How much of a net is as narrow as its narrowest track, and where the longest of that is.
fn narrowest(known: &Known, net: NetId, width: Nm) -> String {
    let tracks = known.design.board.tracks.iter();
    let narrow: Vec<(f64, &Track)> = tracks
        .filter(|track| track.net == net && track.width == width)
        .map(|track| (length(track), track))
        .collect();
    let all: f64 = narrow.iter().map(|(long, _)| long).sum();
    let longest = narrow.iter().max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, track)| {
        let (a, b) = match track.shape {
            TrackShape::Line { start, end } => (start, end),
            TrackShape::Arc(arc) => (arc.start, arc.end),
        };
        let layer = known.design.layer_name(track.layer);
        format!(". The longest from {} to {} on {layer}", known.at(a), known.at(b))
    });
    format!(
        "{} mm of it is {} wide{}",
        trimmed(all / 1e6, 2),
        mm(width),
        longest.unwrap_or_default()
    )
}

fn area(known: &Known, zone: &Zone) -> String {
    let round = Rect::around(zone.outline.iter().flatten().copied());
    let layers = zone.layers.iter().map(|layer| known.design.layer_name(layer));
    let state = if zone.fills.is_empty() { ", without copper" } else { "" };
    format!(
        "Area on {} from {} to {}, clearance {}, priority {}{state}",
        listed(layers, 32),
        known.at(round.min),
        known.at(round.max),
        mm(zone.clearance),
        zone.priority
    )
}

fn copper(known: &Known, net: NetId) -> Vec<String> {
    let (design, facts) = (&known.design, known.design.net(net));
    let areas = design.board.zones.iter();
    let areas: Vec<&Zone> = areas
        .map(|zone| &**zone)
        .filter(|zone| zone.net == net && zone.keepout.is_none())
        .collect();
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
        out.extend((least < most).then(|| narrowest(known, net, least)));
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
        counted(areas.len(), "copper area")
    ));
    out.extend(areas.iter().take(8).map(|zone| area(known, zone)));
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
