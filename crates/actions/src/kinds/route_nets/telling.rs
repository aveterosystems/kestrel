//! What is said of routed nets: in a sentence or two, in lines for whoever reads them, and as places on the board to
//! look at.

use std::collections::BTreeMap;

use ecad_connect::ItemId;
use ecad_model::{Board, Point, TrackShape};
use ecad_route::{FewVias, Many, ManyOptions, Neck, OpenConnection, ShutIn};
use ecad_rules::{ItemId as Thing, shape};

use super::Length;
use crate::{
    Place, Run,
    names::{net_name, of_nets},
    words::{counted, listed},
};

/// With this many connections left open, and this share of all of them, a board of two layers is too full.
const LEAST_OPEN: usize = 5;
const MOST_OPEN: f64 = 0.05;

/// What there is to say besides how much was routed.
pub(super) struct Told {
    pub said: String,
    pub left: Vec<String>,
    pub places: Vec<Place>,
}

/// How much was routed.
pub(super) fn routed(many: &Many, options: &ManyOptions, run: &Run) -> String {
    let board = run.world.board();
    let mut said = said(many, &of_nets(board, &options.nets), run.length);
    if board.copper().count() == 2 && is_too_full(many) {
        said += " Too full for two layers with a whole ground. Try four.";
    }
    said
}

/// Whether so much is left open that more room is what it takes, and not another go.
fn is_too_full(many: &Many) -> bool {
    let open = many.open.len();
    open >= LEAST_OPEN && open as f64 >= MOST_OPEN * many.wanted as f64
}

/// What is left to do or to look at, with the pads that lack spokes.
pub(super) fn of(many: &Many, starved: Vec<Place>, run: &Run) -> Told {
    let (board, length) = (run.world.board(), run.length);
    let (too_long, others): (Vec<&Neck>, Vec<&Neck>) = many.necks.iter().partition(|neck| neck.is_too_long());
    let shut = many.open.iter().find_map(|open| open.shut_in.as_ref());
    let mut said = shut.map_or(String::new(), |shut| format!(" {}.", shut_in(shut, board)));
    if !too_long.is_empty() {
        said += &format!(" {} too long for the heat.", counted(too_long.len(), "neck"));
    }
    if !many.few_vias.is_empty() {
        let places = counted(many.few_vias.len(), "place");
        said += &format!(" Too few vias for the current at {places}.");
    }
    let necks: Vec<String> = others.iter().map(|neck| narrow(neck, board, length)).collect();
    // The worst is enough for a glance.
    if !necks.is_empty() {
        said += &format!(" Narrower at pads: {}.", listed(necks.iter().cloned(), 1));
    }
    let faults = faults(many, starved, &too_long, board, length);
    let mut left = left(many, board, length);
    left.extend(faults.iter().map(|fault| fault.text.clone()));
    if necks.len() > 1 {
        let others = listed(necks[1..].iter().cloned(), 10);
        left.push(format!("Also narrower at pads: {others}"));
    }
    let open = many.open.iter().filter_map(|open| open_place(open, board, length));
    let necks = necks.into_iter().zip(&others);
    let necks = necks.map(|(text, neck)| Place::new(format!("Neck: {text}"), neck.at, Some(neck.layer)));
    Told {
        said,
        left,
        places: open.chain(faults).chain(necks).collect(),
    }
}

/// What was routed and isn't as it should be.
fn faults(many: &Many, starved: Vec<Place>, too_long: &[&Neck], board: &Board, length: Length) -> Vec<Place> {
    let starved = starved.into_iter().map(|pad| Place {
        text: format!("{}: no room for its thermal spokes", pad.text),
        ..pad
    });
    let too_long = too_long.iter().map(|neck| {
        let text = format!("Too long for the heat: {}", narrow(neck, board, length));
        Place::new(text, neck.at, Some(neck.layer))
    });
    let few_vias = many
        .few_vias
        .iter()
        .map(|few| Place::new(few_vias(few, board), few.at, None));
    starved.chain(too_long).chain(few_vias).collect()
}

/// A connection that is still open, at the pad that is shut in or else at one of its ends.
fn open_place(open: &OpenConnection, board: &Board, length: Length) -> Option<Place> {
    let mut ends: Vec<ItemId> = open.from.iter().chain(&open.to).copied().collect();
    if let Some(Thing::Pad(footprint, pad)) = open.shut_in.as_ref().map(|shut| shut.pad) {
        let (footprint, pad) = (footprint as usize, pad as usize);
        ends.insert(0, ItemId::Pad { footprint, pad });
    }
    let at = ends.into_iter().find_map(|item| place_of(item, board))?;
    let text = format!("Not routed: {} {}", net_name(board, open.net), way(open, board, length));
    Some(Place::new(text, at, None))
}

fn place_of(item: ItemId, board: &Board) -> Option<Point> {
    match item {
        ItemId::Pad { footprint, pad } => {
            let part = board.footprints.get(footprint)?;
            Some(shape::pad_centre(part.pads.get(pad)?, &part.place))
        }
        ItemId::Via(n) => Some(board.vias.get(n)?.at),
        ItemId::Track(n) => Some(match board.tracks.get(n)?.shape {
            TrackShape::Line { start, .. } => start,
            TrackShape::Arc(arc) => arc.start,
        }),
        ItemId::Fill { zone, fill } => board.zones.get(zone)?.fills.get(fill)?.outline.first().copied(),
        ItemId::Shape(_) | ItemId::Drawn { .. } => None,
    }
}

/// Such as "Routed 41 connections: 812 mm, 23 vias." or "Routed 38 of 41 connections: 790 mm, 21 vias. 3 still open."
fn said(many: &Many, of: &str, length: Length) -> String {
    let done = many.wanted.saturating_sub(many.open.len());
    let (long, vias) = many.size();
    // A tenth of a millimetre is as much as anyone reads of a total.
    let long = long / 100_000 * 100_000;
    let laid = format!("{}, {}", length(long), counted(vias, "via"));
    let late = if many.is_out_of_time {
        " when the time was up. Allow more, or route again to go on"
    } else {
        ""
    };
    match (many.wanted, many.open.len()) {
        (0, _) => "Nothing to route.".into(),
        (wanted, 0) => format!("Routed {}{of}: {laid}.", counted(wanted, "connection")),
        (wanted, open) if done > 0 => {
            format!("Routed {done} of {wanted} connections{of}: {laid}. {open} still open{late}.")
        }
        (wanted, _) if many.is_out_of_time => {
            format!(
                "The time was up before any of {}{of} was routed. Allow more.",
                counted(wanted, "connection")
            )
        }
        (wanted, _) => format!("No room to route {}{of}.", counted(wanted, "connection")),
    }
}

/// Such as "VM 0.2 mm for 1.9 mm at U2.12 (usually 1 mm, at most 2.4 mm long)".
fn narrow(neck: &Neck, board: &Board, length: Length) -> String {
    let short = |long: i64| length(long / 10_000 * 10_000);
    let (net, pad) = (net_name(board, neck.net), thing(neck.pad, board));
    let (width, usual) = (length(neck.width), length(neck.usual));
    match neck.length {
        Some(long) => {
            let (long, most) = (short(long), short(neck.longest));
            format!("{net} {width} for {long} at {pad} (usually {usual}, at most {most} long)")
        }
        None => format!("{net} via of {width} at {pad} (usually {usual})"),
    }
}

/// Such as "Too few vias for the current: GND 1 of 2 at C3.1, no room for more".
fn few_vias(few: &FewVias, board: &Board) -> String {
    let (net, pad) = (net_name(board, few.net), thing(few.pad, board));
    let FewVias { has, needs, .. } = few;
    format!("Too few vias for the current: {net} {has} of {needs} at {pad}, no room for more")
}

/// Such as "GND: U3.4 to C12.2", one for each connection still open, and why where there is no way at all.
fn left(many: &Many, board: &Board, length: Length) -> Vec<String> {
    let mut nets: BTreeMap<_, Vec<String>> = BTreeMap::new();
    for open in &many.open {
        nets.entry(open.net).or_default().push(way(open, board, length));
    }
    let one = |(net, ways): (_, Vec<String>)| format!("{}: {}", net_name(board, net), ways.join("; "));
    nets.into_iter().map(one).collect()
}

/// Such as "U3.4 to C12.2", and why there is no way where that is known.
fn way(open: &OpenConnection, board: &Board, length: Length) -> String {
    let why = open.shut_in.as_ref();
    let why = why.map(|shut| format!(" ({}: {})", shut_in(shut, board), no_room(shut, length)));
    let (from, to) = (pads_of(&open.from, board), pads_of(&open.to, board));
    format!("{from} to {to}{}", why.unwrap_or_default())
}

/// Such as "U2.12 is shut in by U2.11, U2.13".
fn shut_in(shut: &ShutIn, board: &Board) -> String {
    let mut by: Vec<String> = shut.by.iter().map(|&item| thing(item, board)).collect();
    by.dedup();
    format!("{} is shut in by {}", thing(shut.pad, board), listed(by, 3))
}

/// Such as "no room for a 0.2 mm track with 0.4 mm clearance, or a 0.6 mm via".
fn no_room(shut: &ShutIn, length: Length) -> String {
    // The edge asks for none of its own unless the board says so.
    let clearance = match shut.clearance {
        0 => String::new(),
        clearance => format!(" with {} clearance", length(clearance)),
    };
    let (track, via) = (length(shut.width), length(shut.via));
    format!("no room for a {track} track{clearance}, or a {via} via")
}

/// A pad by its name, anything else by what it is.
pub(super) fn thing(item: Thing, board: &Board) -> String {
    match item {
        Thing::Pad(footprint, pad) => {
            let part = board.footprints.get(footprint as usize);
            let name = part.and_then(|part| Some((part, part.pads.get(pad as usize)?)));
            name.map_or("a pad".into(), |(part, pad)| {
                format!("{}.{}", part.reference(), pad.number)
            })
        }
        Thing::Track(_) => "a track".into(),
        Thing::Via(_) => "a via".into(),
        Thing::Zone(_) | Thing::FootprintZone(..) => "a rule area".into(),
        _ => "the board edge or a drawing".into(),
    }
}

fn pads_of(items: &[ItemId], board: &Board) -> String {
    let pads: Vec<String> = items.iter().filter_map(|item| pad(*item, board)).collect();
    match pads.is_empty() {
        true => "a track".to_owned(),
        false => listed(pads, 2),
    }
}

fn pad(item: ItemId, board: &Board) -> Option<String> {
    let ItemId::Pad { footprint, pad } = item else {
        return None;
    };
    Some(thing(Thing::Pad(footprint as u32, pad as u32), board))
}

#[cfg(test)]
mod tests;
