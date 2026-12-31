//! The Simulate view: asks the solver about the board, paints its answers over the copper and shows their figures.
//!
//! - `setup`: writing what the user says into the solver's setup, and saving it
//! - `trial`: what is worked out before the user has said what any part takes
//! - `cables`: the cables of connectors, `chips`: what data sheets say of parts, and `heatsinks`: what stands on them, in
//!   the setup
//! - `readings`: temperatures measured on the real board, in the setup
//! - `figures`: reading and writing figures with units; `fields`: the boxes they are typed in
//! - `where_from`: the source of each load, and writing one
//! - `worst`: the largest drop and the hottest place in one go, for a proposal
//! - `lost`: the voltage each supply loses, for comparing versions
//! - `flow`: what one track or via has to carry, by the answer or by what the setup draws
//! - `part_heat`: how warm one part gets, by the answer
//! - `solver`: asking the solver, and taking in its answers
//! - `stale`: dropping them when the board is edited
//! - `picture`: turning an answer into colours over the board; `scale`: the bar that says what the colours mean
//! - `pointer`: what the pointer finds on the painted board, and clicks on it
//! - `panel`: the figures, in the properties panel
//! - `loops`: the inductance of switching loops, which has work and colours of its own
//! - `signals`: impedance along lines, which has a solver, colours and marks of its own
//! - `ground`: how whole the ground is
//! - `network`: decoupling, the impedance each load sees into its supply
//! - `emissions`: what the loops of current radiate, against the limits a product is tested to

mod cables;
mod chips;
mod emissions;
mod fields;
mod figures;
mod flow;
mod ground;
mod heatsinks;
mod loops;
mod lost;
mod network;
mod panel;
mod part_heat;
mod picture;
mod pointer;
mod readings;
mod scale;
pub(crate) mod setup;
mod signals;
mod solver;
mod stale;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_cables;
#[cfg(test)]
mod tests_chips;
#[cfg(test)]
mod tests_crosstalk;
#[cfg(test)]
mod tests_heatsinks;
#[cfg(test)]
pub(crate) mod tests_loops;
#[cfg(test)]
mod tests_net_properties;
#[cfg(test)]
mod tests_readings;
#[cfg(test)]
mod tests_surroundings;
#[cfg(test)]
mod tests_undo;
mod trial;
mod where_from;
mod worst;

use std::collections::{HashMap, HashSet};

use ecad_actions::loads::loads_of;
use ecad_model::NetId;
use ecad_needs::{Circuit, Rail};
use ecad_sim::{Background, Measured, Power, Problem, Results, Setup, Study};
use gpui::Task;

use crate::{design::Design, settings::Unit, simulate::picture::ShownResult};

pub(crate) use emissions::{
    Kind as EmitterKind, Spoken, air_words, fast_nets, field_text, guess, margin_text, size_of, sources, spoken,
};
pub(crate) use figures::give_or_take;
pub(crate) use flow::Needs;
pub(crate) use loops::{FAINT, densest_of, loop_name, loops_of, nanohenries, part_name};
pub(crate) use lost::lost;
pub(crate) use network::{Said, hertz_text, is_decoupled_load, ohms_text, said};
pub(crate) use part_heat::PartWarmth;
pub(crate) use picture::densest;
pub(crate) use worst::{Hottest, Loss, Worst, near, over_heat, worst};

/// The results that can be on show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResultKind {
    Drop,
    Current,
    Heat,
    Signals,
    Ground,
    Loops,
    /// The impedance of supplies over frequency, against their target.
    Network,
    /// What the board radiates, against the limits.
    Emissions,
}

/// A net passes while it loses no more than this share of its voltage.
pub(crate) const MOST_LOST: f64 = 0.03;
/// What a board may reach, in °C, until the user says. No standard sets one, so this is our own choice.
const USUAL_LIMIT: f64 = 85.;

/// Something the user can type a figure for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Figure {
    Volts(NetId),
    Takes(NetId, usize),
    Watts(usize),
    /// What a part's data sheet says of its body.
    Body(usize, BodyFigure),
    /// What the heatsink on a part is like.
    Sink(usize, SinkFigure),
    Air,
    /// How warm the board may get.
    BoardLimit,
    /// How fast the air moves.
    Wind,
    /// The copper of the wires at a part, in square millimetres or as a gauge, their pins and what each carries.
    CableSize(usize, Unit),
    CablePins(usize),
    CableAmps(usize),
    /// What was measured at a place, by its row in the list.
    Reading(usize),
    /// Ohms a line should have, how many per cent it may be off, and in how many picoseconds its signal rises.
    Target(NetId),
    Tolerance(NetId),
    Edge(NetId),
    /// The resistance of what drives a line, and of the resistor in series with it.
    DriverOhms(NetId),
    SeriesOhms(NetId),
    /// What hangs on a pin of a line, by its part and its pad there: ohms and picofarads to ground.
    EndOhms(NetId, usize, usize),
    EndFarads(NetId, usize, usize),
    /// How fast one of the user's own protocols is, by its place in the list.
    ProtocolEdge(usize),
    /// The name and the picoseconds of one that is not in the list yet.
    NewProtocol,
    NewProtocolEdge,
    /// The frequency for the loss.
    Hertz,
    /// What the calculator works with while this line is on show.
    WidthOhms(NetId),
    WidthGap(NetId),
    /// The size to take for holes that have none in the file.
    Hole,
    /// A supply's voltage, what it may ripple by in per cent, its current step in amperes, the megahertz up to which that holds, and
    /// the milliohms and nanohenries of its regulator.
    SupplyVolts(NetId),
    Ripple(NetId),
    Step(NetId),
    UpTo(NetId),
    RegulatorOhms(NetId),
    RegulatorHenries(NetId),
    /// The current of the source of emissions on show: megahertz, nanoseconds of rise, per cent of the period high and
    /// amperes. And the metres of every cable.
    EmitHertz,
    EmitRise,
    EmitDuty,
    EmitAmps,
    CableLength,
    /// How far from the board its field is shown, in millimetres.
    FieldHeight,
}

/// Figures from a data sheet: K/W from the chip to the board and to the middle of the top, the metal the chip sits on in
/// mm², and the part's height in mm.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum BodyFigure {
    ToBoard,
    ToTop,
    Metal,
    Height,
}

/// Figures of a heatsink: its sizes in mm, its number of fins, its maker's K/W to the air and the rise in K at which that
/// holds, and the K·cm²/W of the pad under it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum SinkFigure {
    Length,
    Width,
    Height,
    Base,
    Fins,
    FinWidth,
    ToAir,
    AtRise,
    Pad,
}

/// The state of the Simulate view.
pub(crate) struct Simulation {
    pub rails: Vec<Rail>,
    /// The net that is on show.
    net: Option<NetId>,
    pub(crate) setup: Setup,
    unsaved: bool,
    saving: Option<Task<()>>,
    engine: Option<(Background, Task<()>)>,
    /// How many questions there have been, and what the last one asked.
    asked: u64,
    question: Option<(Setup, Study)>,
    /// What the solver is doing now.
    step: Option<&'static str>,
    power: Option<Answer>,
    heat: Option<Answer>,
    lines: signals::Lines,
    ground: ground::GroundFound,
    loops: loops::Loops,
    network: network::Networks,
    emitters: emissions::Emitters,
    problems: Vec<Problem>,
    shown: Option<ShownResult>,
    painting: Option<Task<()>>,
    /// The layer that says the most should come up with the next picture.
    choose: bool,
    fields: HashMap<Figure, fields::Field>,
    /// The source that is being written.
    sourcing: Option<where_from::Sourcing>,
    /// Parts that had a power when the design was opened, and those the user picked since.
    warm: Vec<usize>,
    /// Parts with a cable, and those the user is about to give one.
    cabled: Vec<usize>,
    /// Places that were measured, and those the user is about to give a temperature.
    measured: Vec<Measured>,
    /// The next click on the board says which place was measured.
    picking: bool,
    /// The lists that show everything, not only the first few.
    all: HashSet<&'static str>,
}

/// What the solver said, and what it was asked.
struct Answer {
    results: Results,
    setup: Setup,
    /// The setup is not the user's, but has the same current into every part of one net.
    is_trial: bool,
}

/// What the design itself says of its supplies.
fn rails(design: &Design) -> Vec<Rail> {
    let circuit = Circuit::read(&design.board, &design.schematic);
    circuit.rails(design.facts.net_list.iter().copied())
}

impl Simulation {
    pub(crate) fn new(design: &Design) -> Self {
        let mut setup = design.setup.clone();
        setup.set_loads(loads_of(&design.board));
        let mut rails = if design.has_board { rails(design) } else { vec![] };
        let part = |name: &str| design.facts.part_of.get(name).copied();
        // What the setup says goes before what the design suggests.
        for pins in setup.sources.iter().map(|s| &s.from) {
            let (Some(net), Some(p)) = (design.board.net(&pins.net), part(&pins.part)) else {
                continue;
            };
            let rail = rail(&mut rails, net);
            rail.source = Some(p);
            rail.loads.retain(|l| *l != p);
        }
        for pins in setup.loads.iter().map(|l| &l.from) {
            let (Some(net), Some(p)) = (design.board.net(&pins.net), part(&pins.part)) else {
                continue;
            };
            let rail = rail(&mut rails, net);
            if !rail.loads.contains(&p) {
                rail.loads.push(p);
            }
        }
        // What has figures comes first. The order stays from then on, so that no row moves while it is typed in.
        let named = |n: NetId| design.board.nets.get(n.0 as usize).map(|n| &*n.name);
        let source = |r: &Rail| setup.sources.iter().any(|s| Some(&*s.from.net) == named(r.net));
        rails.sort_by_key(|r| !source(r));
        for r in &mut rails {
            let takes = |p: usize| {
                let from = |f: &ecad_sim::Pins| Some(&*f.net) == named(r.net) && part(&f.part) == Some(p);
                setup.loads.iter().any(|l| from(&l.from))
            };
            r.loads.sort_by_key(|p| !takes(*p));
        }
        // The first one with a load is the most useful to begin with.
        let fed = |r: &&Rail| setup.loads.iter().any(|l| Some(&*l.from.net) == named(r.net));
        Self {
            net: rails.iter().find(fed).or(rails.first()).map(|r| r.net),
            rails,
            unsaved: false,
            saving: None,
            engine: None,
            asked: 0,
            question: None,
            step: None,
            power: None,
            heat: None,
            lines: signals::Lines::new(),
            ground: Default::default(),
            loops: loops::Loops::default(),
            network: network::Networks::default(),
            emitters: emissions::Emitters::default(),
            problems: vec![],
            shown: None,
            painting: None,
            choose: true,
            fields: HashMap::new(),
            sourcing: None,
            warm: setup.parts.iter().filter_map(|p| part(&p.part)).collect(),
            cabled: setup.cables.iter().filter_map(|c| part(&c.part)).collect(),
            measured: setup.readings.iter().map(|r| r.of.clone()).collect(),
            picking: false,
            all: HashSet::new(),
            setup,
        }
    }

    /// What the board may reach, in °C.
    pub(crate) fn board_limit(&self) -> f64 {
        self.setup.board_limit_c.unwrap_or(USUAL_LIMIT)
    }

    fn rail(&self) -> Option<&Rail> {
        self.rails.iter().find(|r| Some(r.net) == self.net)
    }

    /// What has to be worked out for a view, or `None` while there is nothing to work with.
    fn study(&self, what: ResultKind) -> Option<Study> {
        let takes = |l: &ecad_sim::Load| {
            let (ecad_sim::Demand::Amps(v) | ecad_sim::Demand::Watts(v)) = l.draws;
            v > 0.
        };
        let powered = !self.setup.sources.is_empty() && self.setup.loads.iter().any(takes);
        let warm = self.setup.parts.iter().any(|p| p.watts > 0.);
        match what {
            ResultKind::Drop | ResultKind::Current => powered.then_some(Study::Power),
            ResultKind::Heat if powered => Some(Study::Both),
            ResultKind::Heat => warm.then_some(Study::Heat),
            ResultKind::Signals
            | ResultKind::Ground
            | ResultKind::Loops
            | ResultKind::Network
            | ResultKind::Emissions => None,
        }
    }

    fn answer(&self, what: ResultKind) -> Option<&Answer> {
        match what {
            ResultKind::Drop | ResultKind::Current => self.power.as_ref(),
            ResultKind::Heat => self.heat.as_ref(),
            ResultKind::Signals
            | ResultKind::Ground
            | ResultKind::Loops
            | ResultKind::Network
            | ResultKind::Emissions => None,
        }
    }

    /// Whether an answer is about figures that have been changed since, so it is shown faded. A trial is never
    /// about the user's figures.
    fn is_old(&self, answer: &Answer, design: &Design) -> bool {
        !answer.is_trial && answer.setup != self.completed(design)
    }

    /// The most voltage any part on a net loses, and which part, with the voltage of the net itself. A trial says
    /// nothing about whether a net is good enough.
    fn worst(&self, net: &str) -> Option<(f64, String, f64)> {
        self.power.as_ref().filter(|a| !a.is_trial)?.worst(net)
    }

    /// Whether voltage drop was worked out only with currents nobody has given.
    fn is_only_tried(&self) -> bool {
        self.power.as_ref().is_some_and(|a| a.is_trial)
    }
}

impl Answer {
    fn worst(&self, net: &str) -> Option<(f64, String, f64)> {
        let p = self.results.power.as_ref()?;
        let volts = volts_of(self, p, net)?;
        let lost = losses(self, p, net, volts);
        let (part, most) = lost.into_iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
        Some((most, part, volts))
    }
}

fn rail(all: &mut Vec<Rail>, net: NetId) -> &mut Rail {
    let at = all.iter().position(|r| r.net == net).unwrap_or_else(|| {
        all.push(Rail {
            net,
            volts: None,
            source: None,
            loads: vec![],
        });
        all.len() - 1
    });
    &mut all[at]
}

/// Volts at the pins of what feeds a net.
fn volts_of(answer: &Answer, power: &Power, net: &str) -> Option<f64> {
    let at = answer.setup.sources.iter().position(|s| s.from.net == net)?;
    power.sources.get(at).map(|s| s.volts)
}

/// The volts each part on a net loses on the way there and back.
fn losses(answer: &Answer, power: &Power, net: &str, volts: f64) -> Vec<(String, f64)> {
    let on = answer
        .setup
        .loads
        .iter()
        .zip(&power.loads)
        .filter(|(l, _)| l.from.net == net);
    on.map(|(l, r)| (l.from.part.clone(), volts.abs() - r.volts.abs()))
        .collect()
}
