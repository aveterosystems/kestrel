//! Finding what a circuit needs, one file for each sort of need.
//!
//! They run in this order, and a part goes to the first that knows it:
//!
//! - `stages`: which parts regulate, convert or switch a supply. Only looks, and the others go by it.
//! - `crystals`: crystals with their load capacitors and series resistors
//! - `converters`: the parts around a switching converter; `pumps`: those around a charge pump
//! - `loops`: the path that a converter switches its current in
//! - `radio`: antennas and their matching
//! - `filters`: a coil that any other chip drives, with the filter behind it
//! - `sense`: resistors that measure a current
//! - `protection`: what stands between a connector and a chip
//! - `capacitors`: every other capacitor, at a supply pin or at one it sets something at
//!   with `damping` for those behind a resistor
//! - `connectors`: what a connector is there for. Only looks as well.
//! - `resistors`: series, pull and setting resistors, and those of LEDs
//! - `places`: what belongs at an edge, and what gets hot
//! - `groups`: which small parts belong with which large one
//! - `supplies`: the supplies, with what makes them

mod capacitors;
mod connectors;
mod converters;
mod crystals;
mod damping;
mod filters;
pub(crate) mod groups;
mod loops;
mod places;
mod protection;
mod pumps;
mod radio;
mod resistors;
mod sense;
mod stages;
mod supplies;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use ecad_model::{Board, NetId, Nm, Schematic};
use ecad_sim::signals::Signal;

use crate::circuit::{At, Circuit, Sort};
use crate::{Ask, Kind, Need, Origin, Rule, Spot, Sure};
use stages::Stage;

pub use places::Hot;
pub use supplies::Supply;

/// What was found in a circuit.
#[derive(Clone, Debug, Default)]
pub struct Findings {
    pub supplies: Vec<Supply>,
    /// Differential pairs, the positive net first.
    pub pairs: Vec<(NetId, NetId)>,
    /// Parts that get hot.
    pub hot: Vec<Hot>,
    pub needs: Vec<Need>,
}

/// Finds what a circuit needs of its layout. The board may be one without tracks or places, as long as it has the
/// parts and nets of the schematic. It takes a while on a large design: not for the interface thread.
pub fn find(board: &Board, schematic: &Schematic) -> Findings {
    let circuit = Circuit::read(board, schematic);
    find_in(&circuit)
}

fn find_in(circuit: &Circuit) -> Findings {
    let every = || (1..circuit.nets.len() as u32).map(NetId);
    let rails = circuit.rails(every());
    let mut supply_nets = supplies::nets(circuit, &rails);
    let stages = stages::stages(circuit, &supply_nets);
    supply_nets.extend(
        stages
            .iter()
            .flat_map(|stage| stage.outputs.iter().chain(&stage.inputs)),
    );
    let mut finder = Finder {
        circuit,
        supply_nets: &supply_nets,
        stages: &stages,
        needs: vec![],
        taken: HashSet::new(),
        at_stage: vec![],
    };
    finder.crystals();
    finder.converters();
    finder.pumps();
    finder.radio();
    finder.filters();
    finder.sense();
    finder.protection();
    finder.capacitors();
    finder.loops();
    finder.resistors();
    finder.edges();
    let groups = groups::groups(&finder.needs);
    finder.needs.extend(groups);
    Findings {
        supplies: supplies::supplies(circuit, &rails, &supply_nets, &stages),
        pairs: pairs(circuit, every()),
        hot: places::hot(circuit, &stages),
        needs: finder.needs,
    }
}

/// Nets that are named as a pair and lead somewhere. The two ends of a flying capacitor or of a current sense are
/// named alike as well, and a capacitor joins those, and so are the two supplies of an amplifier.
fn pairs(circuit: &Circuit, nets: impl Iterator<Item = NetId>) -> Vec<(NetId, NetId)> {
    let is_line = |net: NetId, other: NetId| {
        let is_joined = |at: At| circuit.sort(at.0) == Sort::Capacitor && circuit.across(at.0, net) == Some(other);
        let is_supply = |at: At| circuit.pin(at).is_supply_name();
        circuit.net(net).pins.len() > 1 && !circuit.on(net).any(|at| is_joined(at) || is_supply(at))
    };
    nets.filter_map(|net| {
        let signal = Signal::of(circuit.board, net);
        let other = signal.partner.filter(|_| signal.net == net)?;
        (is_line(net, other) && is_line(other, net)).then_some((net, other))
    })
    .collect()
}

/// The needs found so far, and the parts that have theirs.
struct Finder<'a> {
    circuit: &'a Circuit<'a>,
    supply_nets: &'a HashSet<NetId>,
    stages: &'a [Stage],
    needs: Vec<Need>,
    taken: HashSet<usize>,
    /// The capacitors at the input or output of a stage, by the place of that.
    at_stage: Vec<(usize, usize)>,
}

/// A part that belongs close to a pin.
struct Near {
    kind: Kind,
    part: usize,
    to: At,
    limit: Option<Nm>,
    /// See [`Ask::Near`]. How the kinds rank follows the order of steps in Texas Instruments SLYT614, page 11 to 13;
    /// the figures are a rule of thumb.
    weight: f64,
    /// What the part is for, to follow its name in the reason.
    why: String,
    sure: Sure,
    rule: Option<&'static Rule>,
}

impl Finder<'_> {
    fn near(&mut self, near: Near) {
        self.taken.insert(near.part);
        let ask = Ask::Near {
            what: Spot::Part(self.circuit.id(near.part)),
            to: self.circuit.pin_name(near.to),
            limit: near.limit,
            weight: near.weight,
        };
        let reason = format!("{} {}.", self.circuit.name(near.part), near.why);
        self.found(near.kind, ask, reason, near.sure, near.rule);
    }

    fn found(&mut self, kind: Kind, ask: Ask, reason: String, sure: Sure, rule: Option<&'static Rule>) {
        self.needs.push(Need {
            kind,
            ask,
            reason,
            sure,
            origin: Origin::Found(rule),
        });
    }

    fn is_free(&self, part: usize) -> bool {
        !self.taken.contains(&part)
    }

    fn is_supply(&self, net: NetId) -> bool {
        self.supply_nets.contains(&net) && !self.circuit.is_ground(net)
    }

    /// The pin that is drawn nearest to a part, out of `among`, or the first when the schematic does not say.
    fn nearest(&self, part: usize, among: impl IntoIterator<Item = At>) -> Option<At> {
        among.into_iter().min_by_key(|&at| self.drawn_from(part, at))
    }

    /// How far from a part a pin is drawn. As far as it goes when they are on different sheets.
    fn drawn_from(&self, part: usize, at: At) -> Nm {
        let own = || 0..self.circuit.part(part).pins.len();
        let gaps = own().filter_map(|k| self.circuit.drawn_apart((part, k), at));
        gaps.min().unwrap_or_else(|| {
            let is_drawn = own().any(|k| self.circuit.pin((part, k)).drawn.is_some());
            // Many designers number the parts of a sheet from the same hundred, which tells the sheets of a board that
            // came without its schematic.
            let numbers = [part, at.0].map(|part| hundred(self.circuit.name(part)));
            match !is_drawn && numbers[0].is_some() && numbers[0] == numbers[1] {
                true => ON_ONE_SHEET,
                false => Nm::MAX,
            }
        })
    }
}

/// Stands for how far apart two parts are drawn that seem to be on one sheet.
const ON_ONE_SHEET: Nm = 100_000_000;

/// The hundred that the number of a part is in, such as 2 for C214. `None` below 100, where numbers run on over all sheets.
fn hundred(reference: &str) -> Option<u32> {
    let number = reference.trim_start_matches(|c: char| !c.is_ascii_digit());
    number.parse::<u32>().ok().map(|n| n / 100).filter(|&n| n > 0)
}
