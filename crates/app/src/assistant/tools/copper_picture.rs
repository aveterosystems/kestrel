//! The copper for `look_at`: a picture of each layer with the nets in colours that have a name, so that the agent sees
//! which copper is whose and reads places off the grid.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashMap},
};

use ecad_documents::Document;
use ecad_fab::Options;
use ecad_model::{Board, LayerId, NetId, Point, Rect, to_mm};
use ecad_nets::is_ground;
use ecad_pdf::CopperLook;
use ecad_render::Colour;
use ecad_rules::shape::pad_centre;
use ecad_sim::Demand;

use super::{
    Answer, Known,
    picture::{ROOM, piece, program},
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
/// More layers than this take a picture each that nobody asked for.
const MOST_LAYERS: usize = 6;

pub(super) fn answer(known: &Known, parts: &[String]) -> Result<Answer, String> {
    if !known.design.has_board {
        return Err("There's no board yet. Call update_board first.".to_owned());
    }
    of_piece(known, piece(known, parts)?.grown(ROOM))
}

/// The copper of a piece of the board.
pub(super) fn of_piece(known: &Known, piece: Rect) -> Result<Answer, String> {
    let board = &known.design.board;
    let first = first_nets(known, piece);
    let coloured = first.iter().zip(COLOURS);
    let mut colours: HashMap<String, Colour> = coloured
        .clone()
        .map(|(net, (_, colour))| (whole_name(board, *net), colour))
        .collect();
    let grounds = board.nets.iter().filter(|net| is_ground(&net.name));
    colours.extend(grounds.map(|net| (net.name.to_string(), GROUND)));
    let open = open(known, piece);
    let mut answer = Answer::default();
    let mut layers = vec![];
    let mut grid = 0.0;
    for layer in shown(board) {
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
        answer.pictures.push(drawn(known, &look)?);
        layers.push(board.layers[layer.0 as usize].name.to_string());
    }
    let mut key: Vec<String> = coloured
        .map(|(net, (name, _))| format!("{} {name}", known.design.net_name(*net)))
        .collect();
    key.extend(["ground grey".to_owned(), "all others beige".to_owned()]);
    answer.text = format!(
        "{}, all seen from above. Grid: {grid} mm, with x at the top and y at the left. Nets: {}. Copper areas are paler \
         than pads and tracks. Pads say their pin and net where there is room: name parts to see more. {}",
        layers.join(", then "),
        key.join(", "),
        match open.len() {
            0 => "Everything here is joined.".to_owned(),
            count => format!("Pink lines: {count} connections still open."),
        }
    );
    Ok(answer)
}

/// The PNG of a layer.
pub(super) fn drawn(known: &Known, look: &CopperLook) -> Result<Vec<u8>, String> {
    let pdf = ecad_pdf::copper(&known.design.board, look)?;
    let picture = Document::from_bytes(pdf, &known.stop)?.picture(1, None, &known.stop)?;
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

/// The nets with pads in a piece of the board that get a colour of their own: those that carry the most by the loads
/// that are set, then those with the most pads.
fn first_nets(known: &Known, piece: Rect) -> Vec<NetId> {
    let board = &known.design.board;
    let mut pads: BTreeMap<NetId, usize> = BTreeMap::new();
    for part in board.footprints.iter() {
        let its = part.pads.iter().filter(|pad| pad.net != NetId::NONE);
        for pad in its.filter(|pad| piece.contains(pad_centre(pad, &part.place))) {
            *pads.entry(pad.net).or_default() += 1;
        }
    }
    let milliamps = |net: NetId| {
        let name = whole_name(board, net);
        let its = known.setup.loads.iter().filter(|load| load.from.net == name);
        let volts = known.setup.sources.iter().find(|source| source.from.net == name);
        let volts = volts.map_or(1.0, |source| source.volts.abs().max(0.1));
        let amps = its.map(|load| match load.draws {
            Demand::Amps(amps) => amps,
            Demand::Watts(watts) => watts / volts,
        });
        (amps.sum::<f64>().abs() * 1e3) as u64
    };
    let mut nets: Vec<_> = pads
        .into_iter()
        .filter(|(net, count)| (*count > 1 || milliamps(*net) > 0) && !is_ground(&whole_name(board, *net)))
        .map(|(net, count)| (Reverse((milliamps(net), count)), net))
        .collect();
    nets.sort_unstable();
    nets.into_iter().map(|(_, net)| net).take(COLOURS.len()).collect()
}

/// The connections still to be made that end in a piece of the board.
fn open(known: &Known, piece: Rect) -> Vec<(Point, Point)> {
    let lines = known
        .connections
        .iter()
        .flat_map(|connections| connections.state.lines());
    let ends = lines.map(|line| (line.from.at, line.to.at));
    ends.filter(|(from, to)| piece.contains(*from) || piece.contains(*to))
        .collect()
}

fn whole_name(board: &Board, net: NetId) -> String {
    board
        .nets
        .get(net.0 as usize)
        .map_or_else(String::new, |net| net.name.to_string())
}
