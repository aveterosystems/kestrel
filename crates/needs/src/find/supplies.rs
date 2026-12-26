//! The supplies of a circuit, with their voltage, what makes them and what draws from them.

use std::collections::HashSet;

use ecad_model::{NetId, PinKind};

use super::{
    places::is_from_the_side,
    stages::{Stage, StageKind},
};
use crate::Rail;
use crate::circuit::{At, Circuit, Sort, is_supply_name};

/// A net that supplies something.
#[derive(Clone, Debug, PartialEq)]
pub struct Supply {
    pub net: NetId,
    /// Where it can be told: from its name, from the type of a fixed regulator, or because a switch passes it on.
    pub volts: Option<f64>,
    /// The regulator, converter, switch or connector it comes from, by its place in the board.
    pub maker: Option<usize>,
    /// What draws from it.
    pub loads: Vec<usize>,
}

/// The nets that supply something, with the grounds. Beyond what [`Circuit::supply_nets`] knows, those with a capacitor
/// and a supply pin or a supply's name, for the many symbols that do not say which pins take power.
pub(super) fn nets(circuit: &Circuit, rails: &[Rail]) -> HashSet<NetId> {
    let mut nets = circuit.supply_nets(rails.iter().map(|r| r.net));
    let is_fed = |net: &NetId| {
        let takes = |at: At| {
            let pin = circuit.pin(at);
            pin.is_supply_name() || pin.says(&["IN", "OUT"])
        };
        // What a chip makes for itself alone has a name of its own only if somebody means it to be used.
        let parts: HashSet<usize> = circuit
            .on(*net)
            .map(|at| at.0)
            .filter(|&p| !circuit.is_small(p))
            .collect();
        let is_named = !circuit.is_unnamed(*net);
        circuit.capacitors_to_ground(*net).next().is_some()
            && (circuit.of_sort(*net, Sort::Chip).any(takes) && (parts.len() > 1 || is_named)
                || is_named && is_supply_name(&circuit.net(*net).short.to_uppercase()))
    };
    let is_other = |net: &NetId| {
        // A chip that only looks at a supply has a capacitor there as well, and so does a crystal.
        let is_line = |at: At| circuit.pin(at).is_shield() || circuit.sort(at.0) == Sort::Crystal;
        let mut chips = circuit.of_sort(*net, Sort::Chip).peekable();
        let is_sensed = chips.peek().is_some() && chips.all(|at| circuit.pin(at).is_sense());
        !circuit.is_ground(*net) && (is_sensed || circuit.on(*net).any(is_line))
    };
    nets.extend((1..circuit.nets.len() as u32).map(NetId).filter(is_fed));
    nets.retain(|net| !is_other(net));
    nets
}

pub(super) fn supplies(circuit: &Circuit, rails: &[Rail], nets: &HashSet<NetId>, stages: &[Stage]) -> Vec<Supply> {
    let made = |net: NetId| stages.iter().find(|s| s.outputs.contains(&net));
    let one = |net: NetId| {
        let stage = made(net);
        let maker = stage.map(|s| s.chip).or_else(|| maker(circuit, net, nets, stages));
        Supply {
            net,
            volts: circuit.net(net).volts.or_else(|| volts_of(circuit, stage?)),
            maker,
            loads: loads(circuit, rails, net, maker),
        }
    };
    let is_used = |net: &NetId| !circuit.is_ground(*net) && circuit.net(*net).pins.len() > 1;
    let mut nets: Vec<NetId> = nets.iter().copied().filter(is_used).collect();
    nets.sort_unstable();
    nets.into_iter().map(one).collect()
}

/// What draws from a net: as its rail has it, or the chips with a supply pin there.
fn loads(circuit: &Circuit, rails: &[Rail], net: NetId, maker: Option<usize>) -> Vec<usize> {
    let known = rails.iter().find(|r| r.net == net).map(|r| r.loads.clone());
    let mut loads = known.filter(|loads| !loads.is_empty()).unwrap_or_else(|| {
        let chips = circuit.of_sort(net, Sort::Chip);
        chips
            .filter(|at| circuit.pin(*at).is_supply_name())
            .map(|at| at.0)
            .collect()
    });
    loads.sort_unstable();
    loads.dedup();
    loads.retain(|load| Some(*load) != maker);
    loads
}

/// What feeds a net that no stage makes: a chip with a power output, a cable, what stands behind a part that leads
/// there, or that part itself.
fn maker(circuit: &Circuit, net: NetId, nets: &HashSet<NetId>, stages: &[Stage]) -> Option<usize> {
    let gives = |at: &At| circuit.pin(*at).kind == PinKind::PowerOut;
    let passes = |at: &At| {
        matches!(
            circuit.sort(at.0),
            Sort::Jumper | Sort::Fuse | Sort::Bead | Sort::Coil | Sort::Diode | Sort::Transistor
        )
    };
    let own = circuit.of_sort(net, Sort::Chip).find(gives).map(|at| at.0);
    let cable = || plug(circuit, net).filter(|&part| is_from_the_side(circuit, part));
    // The part that leads here and the net it leads from.
    let passed: Vec<(usize, NetId)> = circuit
        .on(net)
        .filter(passes)
        .flat_map(|at| circuit.part(at.0).pins.iter().map(move |pin| (at.0, pin.net)))
        .filter(|(_, far)| *far != net && !circuit.is_ground(*far))
        .collect();
    let is_switch = |part: usize| circuit.sort(part) == Sort::Transistor;
    let regulated = || {
        passed.iter().find_map(|&(part, far)| {
            let stage = stages.iter().find(|s| s.outputs.contains(&far))?;
            Some(if is_switch(part) { part } else { stage.chip })
        })
    };
    let behind = || {
        passed
            .iter()
            .find_map(|&(part, far)| plug(circuit, far).or_else(|| nets.contains(&far).then_some(part)))
    };
    // What a chip makes for itself.
    let only = || {
        let mut chips = circuit.on(net).map(|at| at.0).filter(|&p| !circuit.is_small(p));
        let first = chips.next()?;
        chips.all(|p| p == first).then_some(first)
    };
    let found = own
        .or_else(regulated)
        .or_else(cable)
        .or_else(behind)
        .or_else(|| plug(circuit, net));
    found
        .or_else(only)
        .or_else(|| circuit.on(net).find(passes).map(|at| at.0))
}

/// The connector that most likely brings a supply in: one for a cable before a row of pins.
fn plug(circuit: &Circuit, net: NetId) -> Option<usize> {
    let connectors = circuit.of_sort(net, Sort::Connector).map(|at| at.0);
    connectors.min_by_key(|&part| !is_from_the_side(circuit, part))
}

/// The voltage that a fixed regulator makes or a switch passes on.
fn volts_of(circuit: &Circuit, stage: &Stage) -> Option<f64> {
    match stage.kind {
        StageKind::Linear => fixed_volts(circuit, stage.chip),
        // A regulator whose symbol does not say what it is counts as a switch as well.
        StageKind::Switch if circuit.part(stage.chip).says("switch") => match stage.inputs[..] {
            [only] => circuit.net(only).volts,
            _ => None,
        },
        _ => None,
    }
}

/// The voltage in the type of a regulator that makes only one.
pub(super) fn fixed_volts(circuit: &Circuit, chip: usize) -> Option<f64> {
    volts_in(circuit.board.footprints.get(chip)?.value())
}

/// `7805`, `78L05` and `LM7912` have it in the last two digits, and `AP2112K-3.3` after its dash.
fn volts_in(value: &str) -> Option<f64> {
    let digits = |text: &str| {
        text.chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect::<String>()
    };
    let fits = |volts: &f64| (0.5..=48.0).contains(volts);
    let after = value
        .rsplit_once('-')
        .map(|(_, end)| digits(end))
        .filter(|d| d.contains('.'));
    if let Some(volts) = after.and_then(|d| d.parse().ok()).filter(fits) {
        return Some(volts);
    }
    let at = value.find("78").or_else(|| value.find("79"))?;
    // The letter tells how much current it can take.
    let end = digits(value[at + 2..].trim_start_matches(['L', 'M', 'S']));
    let volts: f64 = Some(end).filter(|v| v.len() == 2)?.parse().ok()?;
    let sign = if value[at..].starts_with("79") { -1.0 } else { 1.0 };
    Some(volts).filter(fits).map(|volts| sign * volts)
}

#[cfg(test)]
mod tests {
    use super::volts_in;

    #[test]
    fn fixed_regulators_say_their_voltage() {
        for (value, wanted) in [
            ("7805", Some(5.0)),
            ("LM7912", Some(-12.0)),
            ("78L05", Some(5.0)),
            ("AP2112K-3.3", Some(3.3)),
            ("LM317", None),
            ("TPS7A78", None),
            ("LT1129", None),
        ] {
            assert_eq!(volts_in(value), wanted, "{value}");
        }
    }
}
