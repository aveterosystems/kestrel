//! What is on each net, and which nets carry signals or supplies.

use std::collections::{HashMap, HashSet};

use ecad_model::{Board, Footprint, NetId, Pad, Track, Via};
use ecad_nets::volts;
use ecad_sim::Signals;
use ecad_sim::signals::{Signal, Speeds};

use super::copper::is_ground_net;

#[derive(Default)]
pub(super) struct OnNet<'a> {
    pub tracks: Vec<&'a Track>,
    pub vias: Vec<&'a Via>,
    pub pads: Vec<(usize, &'a Footprint, &'a Pad)>,
}

pub(super) struct Nets<'a> {
    on: HashMap<NetId, OnNet<'a>>,
    pub signals: Vec<NetId>,
    pub supplies: Vec<NetId>,
}

impl<'a> Nets<'a> {
    pub fn new(board: &'a Board) -> Self {
        let mut on: HashMap<NetId, OnNet> = HashMap::new();
        for track in board.tracks.iter() {
            on.entry(track.net).or_default().tracks.push(track);
        }
        for via in board.vias.iter() {
            on.entry(via.net).or_default().vias.push(via);
        }
        for (n, part) in board.footprints.iter().enumerate() {
            for pad in &part.pads {
                on.entry(pad.net).or_default().pads.push((n, part, pad));
            }
        }
        let mut used: Vec<NetId> = on.keys().copied().collect();
        used.retain(|net| *net != NetId::NONE && !is_ground_net(board, *net) && !board.is_unconnected(*net));
        used.sort_unstable();
        let (supplies, signals): (Vec<_>, Vec<_>) = used.into_iter().partition(|net| is_supply(board, *net, &on[net]));
        let signals = with_edges(board, signals, &supplies);
        Self { on, signals, supplies }
    }

    pub fn on(&self, net: NetId) -> &OnNet<'a> {
        &self.on[&net]
    }
}

/// By its name, or by a pin that takes or gives power.
fn is_supply(board: &Board, net: NetId, on: &OnNet) -> bool {
    let name = board.nets.get(net.0 as usize).map_or("", |net| &net.name);
    let is_named = !name.starts_with("Net-(") && volts(name).is_some();
    let is_power = |pad: &Pad| matches!(&*pad.pin_type, "power_in" | "power_out");
    is_named || on.pads.iter().any(|(_, _, pad)| is_power(pad))
}

/// Those with tracks that aren't slow, as nobody minds what the edges of a slow one do.
fn with_edges(board: &Board, nets: Vec<NetId>, supplies: &[NetId]) -> Vec<NetId> {
    let supplies: HashSet<NetId> = supplies.iter().copied().collect();
    let stops = |net| supplies.contains(&net) || is_ground_net(board, net);
    let joined: Vec<Vec<NetId>> = ecad_connect::signals(board, stops)
        .into_iter()
        .map(|signal| signal.nets)
        .collect();
    let speeds = Speeds::new(board, &joined);
    let has_edge = |net: &NetId| speeds.of(Signal::of(board, *net), &Signals::default()).edge().is_some();
    nets.into_iter().filter(has_edge).collect()
}
