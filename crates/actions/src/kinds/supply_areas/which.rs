//! Which nets of a board are worth an area, what they carry and between which pads.

use ecad_model::{Board, LayerId, MM, NetId, Nm, Schematic};
use ecad_needs::Circuit;
use ecad_route::{SupplyNet, current};
use ecad_rules::shape::pad_centre;
use ecad_sim::{Demand, Load, Loads, Pins};

use crate::{kinds::route_nets::USUAL_SUPPLY_WIDTH, loads::loads_of};

/// A supply of less than this is fine as a track: along 50 mm of one that is 0.25 mm wide, 0.25 A lose 25 mV.
const LITTLE: f64 = 0.25;
/// A load with a smaller share of the current than this is joined where the area comes past, and not sought out.
const SMALL_SHARE: f64 = 0.1;

/// A net with no more pads than this only leads from one part to the next.
const FEW_PADS: usize = 8;
/// So far from the part that a supply comes from its capacitors stand.
const BESIDE: Nm = 8 * MM;

/// The nets that are worth an area, those with most current first. With `asked`, only those, whatever they carry.
pub(super) fn supplies(board: &Board, schematic: &Schematic, asked: &[NetId]) -> Vec<SupplyNet> {
    let known = Known::new(board, schematic);
    let nets = (1..board.nets.len() as u32).map(NetId);
    let chosen = nets.filter(|net| match asked.is_empty() {
        true => known.is_worth_it(*net) && !has_copper(board, *net, None),
        false => asked.contains(net),
    });
    let mut out: Vec<SupplyNet> = chosen
        .map(|net| SupplyNet {
            net,
            amps: known.amps(net),
            carrying: known.carrying(net),
        })
        .collect();
    out.sort_by(|a, b| b.amps.total_cmp(&a.amps));
    out
}

/// The nets that the whole current goes along, from a plug to a converter and out of that, with the pads that lie close
/// together. All of a short net, and of one that supplies the board what is beside the part it comes from.
/// `layer` is where they are to go: a power layer elsewhere doesn't spare the way there.
pub(super) fn path(board: &Board, schematic: &Schematic, layer: Option<LayerId>) -> Vec<SupplyNet> {
    let known = Known::new(board, schematic);
    let main = known.circuit.main_path(known.supplies.iter().map(|supply| supply.net));
    let one = |net: NetId| {
        let parts = 0..board.footprints.len();
        let all: Vec<_> = parts.flat_map(|part| pads_of(board, part, net)).collect();
        let at = |(part, pad): (u32, u32)| {
            let part = &board.footprints[part as usize];
            pad_centre(&part.pads[pad as usize], &part.place)
        };
        let carrying = match all.len() <= FEW_PADS {
            true => all,
            false => {
                let first = at(*known.feeding(net).first()?);
                let is_near = |pad: &(u32, u32)| at(*pad).distance(first) <= BESIDE as f64;
                all.into_iter().filter(is_near).collect()
            }
        };
        (carrying.len() > 1).then(|| SupplyNet {
            net,
            amps: known.amps(net),
            carrying,
        })
    };
    let open = main.into_iter().filter(|&net| !has_copper(board, net, layer));
    open.filter_map(one).collect()
}

/// Whether routing everything gives the power path areas, unless it's told otherwise. On two layers the signals share the
/// side with it, so there it takes a load that is too much for a wide track.
pub fn path_wants_areas(board: &Board) -> bool {
    let mut copper = board.copper();
    let (Some(top), true) = (copper.next(), copper.count() <= 1) else {
        return true;
    };
    let loads = loads_of(board);
    let on = |net: &str| -> f64 {
        let loads_on = loads.loads.iter().filter(|load| load.from.net == net);
        loads_on.map(|load| drawn(&loads, load)).sum()
    };
    let most = current::of_track(USUAL_SUPPLY_WIDTH, current::copper_of(board, top), true);
    loads.loads.iter().any(|load| on(&load.from.net) > most)
}

/// What the design says of its supplies, and what was said of its loads.
struct Known<'a> {
    board: &'a Board,
    circuit: Circuit<'a>,
    loads: Loads,
    supplies: Vec<ecad_needs::Supply>,
}

impl<'a> Known<'a> {
    fn new(board: &'a Board, schematic: &'a Schematic) -> Self {
        Self {
            board,
            circuit: Circuit::read(board, schematic),
            loads: loads_of(board),
            supplies: ecad_needs::find(board, schematic).supplies,
        }
    }

    fn name(&self, net: NetId) -> &str {
        &self.board.nets[net.0 as usize].name
    }

    fn supply(&self, net: NetId) -> Option<&ecad_needs::Supply> {
        self.supplies.iter().find(|supply| supply.net == net)
    }

    fn loads_on(&self, net: NetId) -> impl Iterator<Item = &Load> {
        let name = self.name(net);
        self.loads.loads.iter().filter(move |load| load.from.net == name)
    }

    /// All that is taken from a net, in amps.
    fn amps(&self, net: NetId) -> f64 {
        self.loads_on(net).map(|load| drawn(&self.loads, load)).sum()
    }

    fn is_worth_it(&self, net: NetId) -> bool {
        let supply = self.supply(net);
        if !self.loads.loads.is_empty() {
            return self.amps(net) >= LITTLE && (supply.is_some() || !self.circuit.is_switched(net));
        }
        !self.name(net).starts_with("Net-(") && supply.is_some_and(|supply| supply.maker.is_some())
    }

    /// The pads that the current of a net comes from, and then those of all that takes a fair share of it.
    fn carrying(&self, net: NetId) -> Vec<(u32, u32)> {
        let amps = self.amps(net);
        let mut carrying = self.feeding(net);
        let large = self
            .loads_on(net)
            .filter(|load| drawn(&self.loads, load) >= SMALL_SHARE * amps);
        carrying.extend(large.flat_map(|load| pads(self.board, &load.from)));
        if amps == 0. {
            let takers = self.supply(net).into_iter().flat_map(|supply| &supply.loads);
            carrying.extend(takers.flat_map(|&part| pads_of(self.board, part, net)));
        }
        carrying
    }

    fn feeding(&self, net: NetId) -> Vec<(u32, u32)> {
        let source = self.circuit.rails([net]).pop().and_then(|rail| rail.source);
        // The current of a switching regulator comes through its coil, and its chip only senses it.
        let coil = source.filter(|&part| self.board.footprints[part].reference().starts_with('L'));
        let set = self
            .loads
            .sources
            .iter()
            .find(|source| source.from.net == self.name(net));
        if let (None, Some(set)) = (coil, set) {
            return pads(self.board, &set.from);
        }
        // What makes a supply may be a fuse away from the net.
        let maker = self.supply(net).and_then(|supply| supply.maker);
        let parts = [coil, maker, source].into_iter().flatten();
        let mut found = parts.map(|part| pads_of(self.board, part, net));
        found.find(|pads| !pads.is_empty()).unwrap_or_default()
    }
}

/// Whether a net is laid already, in an area or as tracks. With a layer only areas there count.
fn has_copper(board: &Board, net: NetId, on: Option<LayerId>) -> bool {
    let mut areas = board
        .zones
        .iter()
        .filter(|zone| zone.keepout.is_none() && !zone.teardrop && on.is_none_or(|on| zone.layers.contains(on)));
    areas.any(|zone| zone.net == net) || board.tracks.iter().any(|track| track.net == net)
}

fn drawn(loads: &Loads, load: &Load) -> f64 {
    let source = loads.sources.iter().find(|source| source.from.net == load.from.net);
    match (load.draws, source) {
        (Demand::Amps(amps), _) => amps,
        (Demand::Watts(watts), Some(source)) if source.volts != 0. => watts / source.volts.abs(),
        (Demand::Watts(_), _) => 0.,
    }
}

fn pads_of(board: &Board, part: usize, net: NetId) -> Vec<(u32, u32)> {
    let pads = (0..).zip(&board.footprints[part].pads);
    let its = pads.filter(|(_, pad)| pad.net == net);
    its.map(|(pad, _)| (part as u32, pad)).collect()
}

/// The pads that a load or a source is at.
fn pads(board: &Board, pins: &Pins) -> Vec<(u32, u32)> {
    let part = board.footprints.iter().position(|part| part.reference() == pins.part);
    let (Some(part), Some(net)) = (part, board.net(&pins.net)) else {
        return Vec::new();
    };
    let mut pads = pads_of(board, part, net);
    let numbers = &pins.pads;
    let number = |pad: u32| &*board.footprints[part].pads[pad as usize].number;
    pads.retain(|(_, pad)| numbers.is_empty() || numbers.iter().any(|one| one == number(*pad)));
    pads
}
