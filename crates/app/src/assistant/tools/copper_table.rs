//! `read_copper`: the board as one draws copper on it. Each net with what it carries and how wide it runs, and each of
//! its pads with its place, size and layer, so that nothing has to be worked out from a footprint's name.

use std::sync::Arc;

use ecad_actions::kept_clear::kept_clear;
use ecad_assist::{StepWords, Tool};
use ecad_edit::{Item, body};
use ecad_model::{Board, Footprint, LayerId, NetId, Pad, Point, Rect, Side, TrackShape, to_mm};
use ecad_rules::{Constraint, Rules, shape};
use serde_json::{Value, json};

use super::{
    Answer, Known,
    copper_picture::milliamps,
    given,
    picture::piece,
    steps::named,
    writing::{counted, listed, trimmed},
};
use crate::{checks::strokes_of, design::names::by_name};

/// More tracks than this of a net aren't listed.
const MOST_TRACKS: usize = 60;
/// As much of a part's description as says what it is.
const MOST_LETTERS: usize = 60;

pub(super) fn tool() -> Tool {
    Tool {
        name: "read_copper",
        about: "The board as you draw on it, in one table: its edges, rule areas, holes and parts, and each net with its track \
                width, clearance, current and pads, each with name, place, size and layer. Read it before you move \
                parts or draw tracks and areas. With nets, only these, and their tracks, vias and areas too.",
        takes: json!({ "nets": { "type": "array", "items": { "type": "string" } } }),
        needs: &[],
        changes: false,
        words: StepWords {
            running: "Reading",
            done: "Read",
            failed: "Couldn't read",
            what: |given| named(given, "nets", "the copper"),
        },
    }
}

pub(super) fn answer(known: &Known, given: &Value) -> Result<Answer, String> {
    let board = &known.design.board;
    let edge = piece(known, &[])?;
    let mut nets: Vec<NetId> = vec![];
    for name in given::names(given, "nets") {
        nets.extend(known.nets(&name)?);
    }
    let is_all = nets.is_empty();
    if is_all {
        nets = (1..board.nets.len() as u32).map(NetId).collect();
        nets.sort_by(|a, b| by_name(&known.net_name(*a), &known.net_name(*b)));
    }
    let mut out = vec![];
    if is_all {
        out.push(format!(
            "Board: {}. Places and sizes are in mm, x to the right and y down.",
            around(edge)
        ));
        out.push(format!(
            "Copper layers: {}",
            listed(board.copper().map(|layer| name(board, layer)), 32)
        ));
        out.extend(
            kept_clear(board)
                .iter()
                .map(|area| format!("Rule area. {}", area.in_words(board))),
        );
        out.extend(holes(board));
        out.push(format!(
            "\nParts, each with the box round its pads and drawings:\n{}",
            parts(board)
        ));
    }
    let settings = known.design.demands.board.as_ref().ok();
    let rules = settings.map(|settings| Rules::new(board, settings, strokes_of));
    for net in nets {
        let pads = pads(board, net);
        // A pin that nothing joins still stands in the way.
        if is_all && pads.len() < 2 && known.net_name(net).starts_with("unconnected") {
            continue;
        }
        out.push(format!("\n{}", heading(known, rules.as_ref(), net)));
        out.extend(pads);
        if !is_all {
            out.extend(laid(known, net));
        }
    }
    if is_all {
        out.extend(unused(board));
    }
    Ok(Answer::new(out.join("\n")))
}

/// A line for each part, such as "- U4 ATtiny1616 at 130, 87.7, turned 180°, on the top, box x 123 to 136.4, y 82 to 93.4".
fn parts(board: &Board) -> String {
    let mut all: Vec<&Arc<Footprint>> = board.footprints.iter().collect();
    all.sort_by(|a, b| by_name(a.reference(), b.reference()));
    let line = |part: &&Arc<Footprint>| {
        let n = board.footprints.iter().position(|other| Arc::ptr_eq(other, part))?;
        let side = if part.side == Side::Bottom { "bottom" } else { "top" };
        Some(format!(
            "- {} {}{} at {}, turned {}°, on the {side}{}, box {}",
            part.reference(),
            part.value(),
            what_it_is(part),
            at(part.place.at),
            trimmed(part.place.angle, 1),
            if part.locked { ", locked" } else { "" },
            around(body(board, Item::Footprint(n as u32)))
        ))
    };
    let lines: Vec<String> = all.iter().filter_map(line).collect();
    lines.join("\n")
}

/// The beginning of a chip's description, such as " (2-channel ESD protection)". Of a resistor the value says enough.
fn what_it_is(part: &Footprint) -> String {
    let words = part.description.as_deref().filter(|_| part.pads.len() > 2);
    let first = words.and_then(|words| words.split([',', ';']).next());
    let first = first.map(str::trim).filter(|words| !words.is_empty());
    first.map_or(String::new(), |words| {
        format!(" ({})", words.chars().take(MOST_LETTERS).collect::<String>())
    })
}

/// Such as "+5V: 0.8 wide, clearance 0.2, carries 0.42 A, 3 open".
fn heading(known: &Known, rules: Option<&Rules>, net: NetId) -> String {
    let usual = |constraint| {
        let found = rules?.in_force(net, constraint, None);
        let (length, _) = found.usual.or(found.min)?;
        Some(figure(length))
    };
    let mut said = vec![];
    said.extend(usual(Constraint::TrackWidth).map(|width| format!("{width} wide")));
    said.extend(usual(Constraint::Clearance).map(|clearance| format!("clearance {clearance}")));
    let amps = milliamps(known, net) as f64 / 1e3;
    said.extend((amps > 0.).then(|| format!("carries {} A", trimmed(amps, 3))));
    let open = known.connections.as_ref().map_or(0, |all| all.state.missing_on(net));
    said.push(format!("{open} open"));
    format!("{}: {}", known.net_name(net), said.join(", "))
}

/// A line for each pad of a net, such as "- U4.8 PB3 at 126.83, 83.05, 0.6 × 2 on F.Cu".
fn pads(board: &Board, net: NetId) -> Vec<String> {
    let mut all: Vec<(&Footprint, &Pad)> = vec![];
    for part in board.footprints.iter() {
        all.extend(part.pads.iter().filter(|pad| pad.net == net).map(|pad| (&**part, pad)));
    }
    all.sort_by(|a, b| by_name(a.0.reference(), b.0.reference()).then_with(|| by_name(&a.1.number, &b.1.number)));
    all.iter().map(|(part, pad)| line(board, part, pad)).collect()
}

fn line(board: &Board, part: &Footprint, pad: &Pad) -> String {
    let function = pad
        .function
        .as_deref()
        .filter(|name| !name.is_empty() && **name != *pad.number && *name != "~");
    let function = function.map_or(String::new(), |name| format!(" {name}"));
    let round = shape::pad(pad, &part.place, 0).into_iter();
    let round = shape::Outline::new(round.collect()).bounds;
    let layers: Vec<LayerId> = board.copper().filter(|layer| pad.layers.contains(*layer)).collect();
    let on = match layers[..] {
        [layer] => name(board, layer).to_owned(),
        _ => "all layers".to_owned(),
    };
    format!(
        "- {}.{}{function} at {}, {} × {} on {on}",
        part.reference(),
        pad.number,
        at(shape::pad_centre(pad, &part.place)),
        figure(round.max.x - round.min.x),
        figure(round.max.y - round.min.y),
    )
}

/// The tracks, vias and areas of a net.
fn laid(known: &Known, net: NetId) -> Vec<String> {
    let board = &known.design.board;
    let tracks: Vec<String> = board
        .tracks
        .iter()
        .filter(|track| track.net == net)
        .map(|track| {
            let (a, b) = match track.shape {
                TrackShape::Line { start, end } => (start, end),
                TrackShape::Arc(arc) => (arc.start, arc.end),
            };
            format!(
                "{} to {} on {}, {} wide",
                at(a),
                at(b),
                name(board, track.layer),
                figure(track.width)
            )
        })
        .collect();
    let vias = board.vias.iter().filter(|via| via.net == net);
    let vias: Vec<String> = vias.map(|via| at(via.at)).collect();
    let areas = board
        .zones
        .iter()
        .filter(|zone| zone.net == net && zone.keepout.is_none());
    let areas: Vec<String> = areas
        .map(|zone| {
            let layers = zone.layers.iter().map(|layer| name(board, layer));
            let round = Rect::around(zone.outline.iter().flatten().copied());
            format!("{} on {}", around(round), listed(layers, 8))
        })
        .collect();
    let one = |what: &str, all: Vec<String>| {
        (!all.is_empty()).then(|| {
            format!(
                "{}: {}",
                counted(all.len(), what),
                all[..all.len().min(MOST_TRACKS)].join("; ")
            )
        })
    };
    [one("track", tracks), one("via", vias), one("area", areas)]
        .into_iter()
        .flatten()
        .collect()
}

/// The pads that nothing joins, which copper still has to go round.
fn unused(board: &Board) -> Option<String> {
    let lone = |net: NetId| net == NetId::NONE || board.nets[net.0 as usize].name.starts_with("unconnected-(");
    let mut all = vec![];
    for part in board.footprints.iter() {
        let its = part
            .pads
            .iter()
            .filter(|pad| lone(pad.net) && board.copper().any(|layer| pad.layers.contains(layer)));
        all.extend(its.map(|pad| line(board, part, pad)));
    }
    (!all.is_empty()).then(|| format!("\nJoined to nothing, but in the way:\n{}", all.join("\n")))
}

/// Holes of parts without copper, such as those for screws.
fn holes(board: &Board) -> Option<String> {
    let mut all = vec![];
    for part in board.footprints.iter() {
        let its = part.pads.iter().filter(|pad| pad.kind == ecad_model::PadKind::Unplated);
        let its = its.filter_map(|pad| Some((shape::pad_centre(pad, &part.place), pad.drill?.0)));
        all.extend(
            its.map(|(place, across)| format!("{} at {}, {} across", part.reference(), at(place), figure(across))),
        );
    }
    (!all.is_empty()).then(|| format!("Holes without copper: {}", listed(all, 40)))
}

fn around(round: Rect) -> String {
    let (min, max) = (round.min, round.max);
    format!(
        "x {} to {}, y {} to {}",
        figure(min.x),
        figure(max.x),
        figure(min.y),
        figure(max.y)
    )
}

fn at(place: Point) -> String {
    format!("{}, {}", figure(place.x), figure(place.y))
}

fn figure(length: ecad_model::Nm) -> String {
    trimmed(to_mm(length), 2)
}

fn name(board: &Board, layer: LayerId) -> &str {
    &board.layers[layer.0 as usize].name
}
