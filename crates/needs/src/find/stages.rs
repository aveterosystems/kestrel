//! Which parts turn one supply into another: converters with a coil, linear regulators, references and switches.

use std::collections::HashSet;

use ecad_model::{NetId, PinKind};

use super::supplies::fixed_volts;
use crate::circuit::{At, Circuit, Pin, Sort};

/// A part that makes one supply from another.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Stage {
    pub kind: StageKind,
    /// The chip that regulates or switches.
    pub chip: usize,
    /// The nets it takes its power from.
    pub inputs: Vec<NetId>,
    /// The nets it makes.
    pub outputs: Vec<NetId>,
    /// The nets that swing between input and ground, and the coil on them.
    pub switching: Vec<NetId>,
    pub coil: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StageKind {
    Buck,
    Boost,
    BuckBoost,
    Linear,
    /// It makes a voltage to measure by.
    Reference,
    /// It passes its input on as it is, or not at all.
    Switch,
}

impl StageKind {
    pub fn has_coil(self) -> bool {
        matches!(self, Self::Buck | Self::Boost | Self::BuckBoost)
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::Buck => "buck converter",
            Self::Boost => "boost converter",
            Self::BuckBoost => "buck-boost converter",
            Self::Linear => "linear regulator",
            Self::Reference => "voltage reference",
            Self::Switch => "power switch",
        }
    }
}

const SWITCH_PINS: &[&str] = &["SW", "LX", "PH", "PHASE", "VSW", "SWITCH", "DCC", "VLXSMPS", "L", "SWN"];

/// In the order that says most about where the power comes in.
const INPUT_PINS: &[&[&str]] = &[
    &["PVIN", "PVDD", "VINP", "PMID"],
    &["VIN", "VI", "IN", "VBAT", "VBUS", "VSUP", "VS"],
    &["VCC", "VDD", "AVIN", "VSYS", "VDDH"],
];

pub(super) const OUTPUT_PINS: &[&str] = &["VOUT", "OUT", "VO", "PVOUT", "VOUTP", "SYS"];

pub(super) fn stages(circuit: &Circuit, supply_nets: &HashSet<NetId>) -> Vec<Stage> {
    let mut found: Vec<Stage> = circuit
        .all(Sort::Coil)
        .filter_map(|coil| converter(circuit, coil))
        .collect();
    let converting: HashSet<usize> = found.iter().map(|s| s.chip).collect();
    let others = circuit.all(Sort::Chip).filter(|chip| !converting.contains(chip));
    found.extend(others.filter_map(|chip| passing(circuit, chip, supply_nets)));
    found
}

/// The converter around a coil. A coil that filters a supply has none.
fn converter(circuit: &Circuit, coil: usize) -> Option<Stage> {
    let ends = circuit.ends(coil)?;
    let switched = ends.map(|end| switcher(circuit, end, coil));
    let (chip, switching, far) = match switched {
        [Some(one), Some(other)] if one == other => (one, ends.to_vec(), None),
        [Some(chip), _] => (chip, vec![ends[0]], Some(ends[1])),
        [None, Some(chip)] => (chip, vec![ends[1]], Some(ends[0])),
        [None, None] => return None,
    };
    let inputs = input_nets(circuit, chip, &switching);
    let made = |net: &NetId| !circuit.is_ground(*net) && !switching.contains(net) && !inputs.contains(net);
    let named: Vec<NetId> = nets_with(circuit, chip, |pin| pin.says(OUTPUT_PINS))
        .filter(made)
        .collect();
    let Some(far) = far else {
        return Some(Stage {
            kind: StageKind::BuckBoost,
            chip,
            inputs,
            outputs: named,
            switching,
            coil: Some(coil),
        });
    };
    let rectified = rectified(circuit, switching[0]);
    let is_boost = rectified.is_some() || inputs.contains(&far);
    let (kind, inputs, outputs) = if is_boost {
        (StageKind::Boost, vec![far], rectified.map_or(named, |net| vec![net]))
    } else {
        (StageKind::Buck, inputs, vec![far])
    };
    Some(Stage {
        kind,
        chip,
        inputs,
        outputs,
        switching,
        coil: Some(coil),
    })
}

/// The chip that switches this end of a coil: by the name of its pin, or because a diode or two transistors are there
/// as well and no large capacitor is.
fn switcher(circuit: &Circuit, net: NetId, coil: usize) -> Option<usize> {
    let mut chips = circuit.of_sort(net, Sort::Chip);
    if let Some(at) = chips.find(|at| circuit.pin(*at).says(SWITCH_PINS)) {
        return Some(at.0);
    }
    let is_switched = |sort| circuit.of_sort(net, sort).any(|at| at.0 != coil);
    if is_held(circuit, net) || circuit.is_ground(net) || !(is_switched(Sort::Diode) || is_switched(Sort::Transistor)) {
        return None;
    }
    let own = circuit.of_sort(net, Sort::Chip).map(|at| at.0).next();
    // The controller of transistors is at their gates.
    let gates = || {
        let transistors = circuit
            .of_sort(net, Sort::Transistor)
            .flat_map(|at| &circuit.part(at.0).pins);
        let mut driven = transistors
            .map(|pin| pin.net)
            .filter(|n| *n != net && !circuit.is_ground(*n));
        driven.find_map(|n| circuit.of_sort(n, Sort::Chip).map(|at| at.0).next())
    };
    own.or_else(gates)
}

/// Whether a capacitor keeps a net from swinging. A snubber is far smaller than this.
pub(super) fn is_held(circuit: &Circuit, net: NetId) -> bool {
    circuit
        .capacitors_to_ground(net)
        .any(|c| circuit.part(c).amount.is_none_or(|farads| farads > 1e-8))
}

/// Where the diode at a switch node leads when it is not to ground.
fn rectified(circuit: &Circuit, switching: NetId) -> Option<NetId> {
    let mut diodes = circuit
        .of_sort(switching, Sort::Diode)
        .filter_map(|at| circuit.across(at.0, switching));
    diodes.find(|net| !circuit.is_ground(*net) && circuit.capacitors_to_ground(*net).next().is_some())
}

/// The nets on the pins of a chip that `wanted` takes, each once.
fn nets_with<'a>(
    circuit: &'a Circuit,
    chip: usize,
    wanted: impl Fn(&Pin) -> bool + 'a,
) -> impl Iterator<Item = NetId> + 'a {
    let mut seen = HashSet::new();
    let pins = circuit.part(chip).pins.iter().filter(move |pin| wanted(pin));
    pins.map(|pin| pin.net).filter(move |net| seen.insert(*net))
}

/// The nets a converter takes its power from, by the names of its pins and the capacitors on them.
fn input_nets(circuit: &Circuit, chip: usize, switching: &[NetId]) -> Vec<NetId> {
    let fits = |net: &NetId| {
        !circuit.is_ground(*net) && !switching.contains(net) && circuit.capacitors_to_ground(*net).next().is_some()
    };
    let by_name = INPUT_PINS.iter().map(|names| {
        nets_with(circuit, chip, |pin| pin.says(names))
            .filter(fits)
            .collect::<Vec<_>>()
    });
    by_name.into_iter().find(|nets| !nets.is_empty()).unwrap_or_default()
}

/// A part that passes a supply on without a coil.
fn passing(circuit: &Circuit, chip: usize, supply_nets: &HashSet<NetId>) -> Option<Stage> {
    let is_supply = |net: &NetId| supply_nets.contains(net) && !circuit.is_ground(*net);
    let input = |pin: &Pin| pin.kind != PinKind::Output && pin.says(&["VIN", "VI", "IN", "PWR_IN", "VCC"]);
    let output = |pin: &Pin| {
        let is_power = !matches!(
            pin.kind,
            PinKind::Output | PinKind::Input | PinKind::Bidirectional | PinKind::TriState
        );
        is_power && pin.says(OUTPUT_PINS)
    };
    let inputs: Vec<NetId> = nets_with(circuit, chip, input).filter(is_supply).collect();
    let made = |net: &NetId| !circuit.is_ground(*net) && !inputs.contains(net);
    let is_named = |net: &NetId| {
        is_supply(net)
            || circuit
                .on(*net)
                .any(|at| at.0 == chip && circuit.pin(at).says(&["VOUT"]))
    };
    let outputs: Vec<NetId> = nets_with(circuit, chip, output).filter(is_named).filter(made).collect();
    if inputs.is_empty() || outputs.is_empty() {
        return None;
    }
    let part = circuit.part(chip);
    let says = |words: &[&str]| words.iter().any(|word| part.says(word));
    let is_named_linear = says(&["regulator", "ldo", "dropout"]) && !says(&["switch"]);
    let is_linear = is_named_linear || fixed_volts(circuit, chip).is_some();
    Some(Stage {
        kind: match is_linear {
            _ if says(&["reference_voltage", "voltage reference"]) => StageKind::Reference,
            true => StageKind::Linear,
            false => StageKind::Switch,
        },
        chip,
        inputs,
        outputs,
        switching: vec![],
        coil: None,
    })
}

/// The pin of a stage on a net: that of the coil or of the diode when the current comes through one, or its own.
pub(super) fn pin_at(circuit: &Circuit, stage: &Stage, net: NetId) -> Option<At> {
    let coil = stage.coil.and_then(|coil| circuit.pin_on(coil, net));
    let names: &[&str] = if stage.outputs.contains(&net) {
        OUTPUT_PINS
    } else {
        &["VIN", "VI", "IN", "PVIN"]
    };
    let power = |at: &At| {
        let pin = circuit.pin(*at);
        let is_other = || pin.is_supply_name() || matches!(pin.kind, PinKind::PowerIn | PinKind::PowerOut);
        // A supply pin will do when none is named for its side.
        (!pin.says(names), !is_other())
    };
    let own = circuit.on(net).filter(|at| at.0 == stage.chip).min_by_key(power);
    let diodes = stage
        .switching
        .iter()
        .flat_map(|node| circuit.of_sort(*node, Sort::Diode));
    let diode = diodes.filter_map(|at| circuit.pin_on(at.0, net)).next();
    coil.or(diode).or(own)
}
