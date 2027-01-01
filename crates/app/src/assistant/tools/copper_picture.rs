//! The copper for `look_at`: a picture of each layer with the nets in colours that have a name, so that the agent sees
//! which copper is whose and reads places off the grid.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use ecad_actions::names;
use ecad_documents::Document;
use ecad_fab::Options;
use ecad_model::{Board, Footprint, LayerId, NetId, Point, Rect, Track, to_mm};
use ecad_nets::is_ground;
use ecad_pdf::CopperLook;
use ecad_render::Colour;
use ecad_rules::shape::pad_centre;
use ecad_sim::Demand;
use serde_json::Value;

use super::{
    Answer, Known, given,
    picture::{ROOM, area, piece, program},
};

/// Colours that can be told apart and named, for the nets that carry or join the most.
const COLOURS: [(&str, Colour); 8] = [
    ("red", [0.90, 0.10, 0.10, 1.0]),
    ("blue", [0.15, 0.35, 0.95, 1.0]),
    ("green", [0.05, 0.62, 0.20, 1.0]),
    ("orange", [1.00, 0.55, 0.00, 1.0]),
    ("purple", [0.55, 0.20, 0.85, 1.0]),
    ("turquoise", [0.00, 0.72, 0.75, 1.0]),
    ("brown", [0.52, 0.32, 0.10, 1.0]),
    ("yellow", [0.92, 0.82, 0.00, 1.0]),
];
pub(super) const GROUND: Colour = [0.55, 0.55, 0.55, 1.0];
const OTHERS: Colour = [0.80, 0.78, 0.62, 1.0];
/// Dots along the longer side of a picture of the board. Names can still be read close up, and at 2000 it costs three
/// times as much.
pub(super) const FINE: u16 = 1120;
/// More layers than this take a picture each that nobody asked for.
const MOST_LAYERS: usize = 6;

/// What of the copper to show.
pub(super) struct Wanted {
    pub piece: Rect,
    /// Only these in colours, and only what is open of them. None for those that carry or join the most.
    pub nets: Vec<NetId>,
    /// None for all with something on them. An inner layer that is one plane is only shown when asked for alone.
    pub layers: Vec<LayerId>,
}

pub(super) fn answer(known: &Known, given: &Value) -> Result<Answer, String> {
    if !known.design.has_board {
        return Err("There's no board yet. Call update_board first.".to_owned());
    }
    let board = &known.design.board;
    let mut nets = vec![];
    for name in given::names(given, "nets") {
        nets.extend(known.nets(&name)?);
    }
    let layer = given["layer"].as_str().map(|name| names::copper(board, name));
    let parts = given::names(given, "parts");
    let around_nets = Rect::around(pads(board).filter(|(net, _)| nets.contains(net)).map(|(_, at)| at));
    let piece = match area(given)? {
        Some(area) => area,
        None if parts.is_empty() && !around_nets.is_empty() => around_nets.grown(ROOM),
        None => piece(known, &parts)?.grown(ROOM),
    };
    let layers = layer.transpose()?.into_iter().collect();
    pictures(known, &Wanted { piece, nets, layers })
}

/// The places of all pads with a net.
fn pads(board: &Board) -> impl Iterator<Item = (NetId, Point)> + '_ {
    let of = |part: &'_ Arc<Footprint>| {
        let part = part.clone();
        (0..part.pads.len()).map(move |n| (part.pads[n].net, pad_centre(&part.pads[n], &part.place)))
    };
    board
        .footprints
        .iter()
        .flat_map(of)
        .filter(|(net, _)| *net != NetId::NONE)
}

/// A picture of each layer.
pub(super) fn pictures(known: &Known, wanted: &Wanted) -> Result<Answer, String> {
    let (board, piece) = (&known.design.board, wanted.piece);
    let first = match wanted.nets.is_empty() {
        true => first_nets(known, piece),
        false => wanted.nets.clone(),
    };
    let coloured = first.iter().zip(COLOURS);
    let mut colours: HashMap<String, Colour> = coloured
        .clone()
        .map(|(net, (_, colour))| (whole_name(board, *net), colour))
        .collect();
    let grounds = board.nets.iter().filter(|net| is_ground(&net.name));
    colours.extend(grounds.map(|net| (net.name.to_string(), GROUND)));
    let open = open(known, wanted);
    let mut answer = Answer::default();
    let (mut layers, mut planes) = (vec![], vec![]);
    let mut grid = 0.0;
    for layer in shown(board) {
        let name = board.layers[layer.0 as usize].name.to_string();
        if !wanted.layers.is_empty() && !wanted.layers.contains(&layer) {
            continue;
        }
        if let Some(net) = plane(board, layer).filter(|_| wanted.layers.len() != 1) {
            planes.push(format!("{name} isn't shown: it's all {}. ", known.design.net_name(net)));
            continue;
        }
        let look = CopperLook {
            layer,
            piece,
            colours: &colours,
            others: OTHERS,
            open: &open,
            painted: &[],
            options: Options::new("", program()),
        };
        grid = to_mm(look.grid());
        answer.pictures.push(drawn(known, &look, FINE)?);
        layers.push(name);
    }
    let mut key: Vec<String> = coloured
        .map(|(net, (name, _))| format!("{} {name}", known.design.net_name(*net)))
        .collect();
    key.extend(["ground grey".to_owned(), "all others beige".to_owned()]);
    answer.text = format!(
        "{}, all seen from above. {}Grid: {grid} mm, with x at the top and y at the left. Nets: {}. Copper areas are paler \
         than pads and tracks. Name parts, or a smaller area_mm, to see the pins and nets of more pads. {}",
        layers.join(", then "),
        planes.concat(),
        key.join(", "),
        match open.len() {
            0 => "Everything here is joined.".to_owned(),
            count => format!("Pink lines: {count} connections still open."),
        }
    );
    Ok(answer)
}

/// The layers whose tracks or pads an action changed, so that a picture of the others says nothing new.
pub(super) fn changed(before: &Board, after: &Board) -> Vec<LayerId> {
    let tracks = |board: &Board, layer| -> Vec<Track> {
        let on_it = board.tracks.iter().filter(|track| track.layer == layer);
        on_it.cloned().collect()
    };
    let parts = before.footprints.iter().zip(after.footprints.iter());
    let moved: Vec<_> = parts.filter(|(old, new)| old != new).map(|(_, new)| new).collect();
    let has_moved_pad = |layer| {
        let mut pads = moved.iter().flat_map(|part| &part.pads);
        pads.any(|pad| pad.layers.contains(layer))
    };
    let all = after.copper();
    all.filter(|&layer| has_moved_pad(layer) || tracks(before, layer) != tracks(after, layer))
        .collect()
}

/// The PNG of a layer, with no more dots than `longest` along its longer side.
pub(super) fn drawn(known: &Known, look: &CopperLook, longest: u16) -> Result<Vec<u8>, String> {
    let pdf = ecad_pdf::copper(&known.design.board, look)?;
    let picture = Document::from_bytes(pdf, &known.stop)?.picture_within(longest, 1, None, &known.stop)?;
    Ok(picture.png)
}

/// The outer layers, and those inside that have something on them.
pub(super) fn shown(board: &Board) -> Vec<LayerId> {
    let copper: Vec<LayerId> = board.copper().collect();
    let is_outer = |layer: &LayerId| Some(layer) == copper.first() || Some(layer) == copper.last();
    let has_copper = |layer: LayerId| {
        let on_tracks = board.tracks.iter().any(|track| track.layer == layer);
        on_tracks
            || board
                .zones
                .iter()
                .any(|zone| zone.fills.iter().any(|fill| fill.layer == layer))
    };
    let all = copper.iter().filter(|layer| is_outer(layer) || has_copper(**layer));
    all.copied().take(MOST_LAYERS).collect()
}

/// The net of an inner layer that holds nothing but its copper, so that a picture of it says no more than its name.
pub(super) fn plane(board: &Board, layer: LayerId) -> Option<NetId> {
    let is_outer = board.copper().next() == Some(layer) || board.copper().last() == Some(layer);
    let mut nets = board
        .zones
        .iter()
        .filter(|zone| zone.fills.iter().any(|fill| fill.layer == layer))
        .map(|zone| zone.net);
    let net = nets.next()?;
    let has_tracks = board.tracks.iter().any(|track| track.layer == layer);
    (!is_outer && !has_tracks && nets.all(|other| other == net)).then_some(net)
}

/// The nets with pads in a piece of the board that get a colour of their own: those that carry the most by the loads
/// that are set, then those with the most pads.
fn first_nets(known: &Known, piece: Rect) -> Vec<NetId> {
    let board = &known.design.board;
    let mut count: BTreeMap<NetId, usize> = BTreeMap::new();
    for (net, _) in pads(board).filter(|(_, at)| piece.contains(*at)) {
        *count.entry(net).or_default() += 1;
    }
    let mut nets: Vec<_> = count
        .into_iter()
        .filter(|(net, count)| (*count > 1 || milliamps(known, *net) > 0) && !is_ground(&whole_name(board, *net)))
        .map(|(net, count)| (Reverse((milliamps(known, net), count)), net))
        .collect();
    nets.sort_unstable();
    nets.into_iter().map(|(_, net)| net).take(COLOURS.len()).collect()
}

/// What the loads that are set take from a net.
pub(super) fn milliamps(known: &Known, net: NetId) -> u64 {
    let name = whole_name(&known.design.board, net);
    let its = known.setup.loads.iter().filter(|load| load.from.net == name);
    let volts = known.setup.sources.iter().find(|source| source.from.net == name);
    let volts = volts.map_or(1.0, |source| source.volts.abs().max(0.1));
    let amps = its.map(|load| match load.draws {
        Demand::Amps(amps) => amps,
        Demand::Watts(watts) => watts / volts,
    });
    (amps.sum::<f64>().abs() * 1e3) as u64
}

/// The connections still to be made that end in a piece of the board.
fn open(known: &Known, wanted: &Wanted) -> Vec<(Point, Point)> {
    let Wanted { piece, nets, .. } = wanted;
    let lines = known
        .connections
        .iter()
        .flat_map(|connections| connections.state.lines());
    let ends = lines
        .filter(|line| nets.is_empty() || nets.contains(&line.net))
        .map(|line| (line.from.at, line.to.at));
    ends.filter(|(from, to)| piece.contains(*from) || piece.contains(*to))
        .collect()
}

fn whole_name(board: &Board, net: NetId) -> String {
    board
        .nets
        .get(net.0 as usize)
        .map_or_else(String::new, |net| net.name.to_string())
}
