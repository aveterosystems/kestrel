//! What can radiate on a board: the loops of converters, the fastest signals and the cables at connectors. The window
//! and the assistant both find them here.

use std::collections::HashSet;

use ecad_model::{Board, NetId, Rect, to_mm};
use ecad_needs::{Rail, is_connector, signal_loop};
use ecad_nets::is_ground;
use ecad_render::Item as Drawn;
use ecad_sim::{
    Signals,
    loops::Loop,
    signals::{Signal, Speed, Speeds},
};

use super::Kind;
use crate::{
    design::Design,
    simulate::{loop_name, loops_of, part_name, signals::signals},
};

/// So many of the fastest signals are looked at. Each takes a solve of its own.
// shortcut: the eight fastest single-ended signals only, as each is a loop solve of seconds; take more once solves are
// quicker
const MOST_SIGNALS: usize = 8;

/// A source as it is found.
pub(crate) struct Seen {
    pub kind: Kind,
    pub asked: Option<Loop>,
    pub name: String,
    /// What the setup keeps its figures under.
    pub of: String,
    /// The parts it goes through.
    pub parts: Vec<usize>,
}

/// The fastest single-ended signals that something names the speed of, quickest first, with their speed. A pair
/// carries its current there and back side by side, so it is left out.
// shortcut: differential pairs and their imbalance aren't looked at; add them with a model of skew
pub(crate) fn fast_nets(design: &Design, rails: &[Rail], said: &Signals) -> Vec<(NetId, Speed)> {
    let board = &design.board;
    let supplies: HashSet<NetId> = rails.iter().map(|r| r.net).collect();
    let stops =
        |n: NetId| supplies.contains(&n) || board.nets.get(n.0 as usize).is_some_and(|net| is_ground(&net.name));
    let joined: Vec<Vec<NetId>> = ecad_connect::signals(board, stops)
        .into_iter()
        .map(|s| s.nets)
        .collect();
    let speeds = Speeds::new(board, &joined);
    let single = signals(design, &supplies)
        .into_iter()
        .filter(|s: &Signal| s.partner.is_none());
    let mut fast: Vec<(f64, NetId, Speed)> = single
        .filter_map(|signal| {
            let speed = speeds.of(signal, said);
            let rise = speed.edge().filter(|_| speed.told.is_some())?.long_rise();
            Some((rise, signal.net, speed))
        })
        .collect();
    fast.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    fast.into_iter()
        .take(MOST_SIGNALS)
        .map(|(_, net, speed)| (net, speed))
        .collect()
}

/// Every source of the board, with the loop of each that has one. Finding the loops of converters takes a while on a
/// large design.
pub(crate) fn sources(design: &Design, signals: &[NetId]) -> Vec<Seen> {
    let board = &design.board;
    let mut all: Vec<Seen> = vec![];
    let parts_of = |asked: &Loop| asked.switches.iter().chain(&asked.capacitors).map(|p| p.part).collect();
    for asked in loops_of(board, &design.schematic) {
        let mut of = loop_name(board, &asked);
        // A chip with several converters has a loop for each.
        if all.iter().any(|seen| seen.of == of) {
            of = format!("{of}, {}", part_name(board, &asked.capacitors[0]));
        }
        all.push(Seen {
            kind: Kind::Converter,
            name: format!("{of} loop"),
            of,
            parts: parts_of(&asked),
            asked: Some(asked),
        });
    }
    for &net in signals {
        let name = board
            .nets
            .get(net.0 as usize)
            .map_or(String::new(), |n| n.name.to_string());
        all.extend(signal_loop(board, net).map(|asked| Seen {
            kind: Kind::Signal(net),
            name: name.rsplit('/').next().unwrap_or(&name).to_owned(),
            of: name,
            parts: parts_of(&asked),
            asked: Some(asked),
        }));
    }
    let connectors = board
        .footprints
        .iter()
        .enumerate()
        .filter(|(_, f)| is_connector(f.reference()));
    for (part, footprint) in connectors {
        all.push(Seen {
            kind: Kind::Cable,
            asked: None,
            name: format!("{} cable", footprint.reference()),
            of: footprint.reference().to_owned(),
            parts: vec![part],
        });
    }
    all
}

/// How far across the parts of a source reach, in metres: the longer side of the box round them.
pub(crate) fn size_of(board: &Board, parts: &[usize]) -> f64 {
    let boxes = parts.iter().map(|p| Drawn::Footprint(*p as u32).bounds(board));
    boxes
        .reduce(Rect::union)
        .map_or(0., |b| to_mm((b.max.x - b.min.x).max(b.max.y - b.min.y)) * 1e-3)
}
