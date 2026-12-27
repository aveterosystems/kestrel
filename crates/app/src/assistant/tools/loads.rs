//! What the solver works with: the user's setup, and what was given with the question.

use ecad_model::NetId;
use ecad_needs::Rail;
use ecad_sim::{Demand, Setup};
use serde_json::Value;

use super::{Known, given::figure};
use crate::simulate::setup::Supplies;

pub(super) fn with(known: &Known, given: &Value) -> Result<Setup, String> {
    let mut setup = known.setup.clone();
    let mut supplies = Supplies {
        design: &known.design,
        setup: &mut setup,
    };
    for one in all(given, "supplies") {
        let volts = figure(one, "volts")?.ok_or("A supply needs volts.")?;
        supplies.feed(net(known, one)?, part(known, one)?, volts);
    }
    for one in all(given, "loads") {
        let (net, part) = (net(known, one)?, part(known, one)?);
        is_on(known, part, net)?;
        let draws = match (figure(one, "amps")?, figure(one, "watts")?) {
            (Some(amps), _) => Demand::Amps(amps),
            (None, Some(watts)) => Demand::Watts(watts),
            (None, None) => return Err(format!("Say how many amps {} takes.", known.part_name(part))),
        };
        supplies.draw(&rail(known, net), part, Some(draws));
        let name = known.whole_name(net);
        if !supplies.setup.sources.iter().any(|source| source.from.net == name) {
            let name = known.net_name(net);
            return Err(format!(
                "It isn't known what feeds {name}. Give it in supplies, with part and volts."
            ));
        }
    }
    for one in all(given, "heat") {
        let watts = figure(one, "watts")?.ok_or("A part that gives off heat needs watts.")?;
        supplies.warm(part(known, one)?, Some(watts));
    }
    Ok(setup)
}

fn all<'a>(given: &'a Value, key: &str) -> &'a [Value] {
    given[key].as_array().map_or(&[], Vec::as_slice)
}

fn part(known: &Known, one: &Value) -> Result<usize, String> {
    known.part(one["part"].as_str().unwrap_or_default())
}

fn net(known: &Known, one: &Value) -> Result<NetId, String> {
    known.net(one["net"].as_str().unwrap_or_default())
}

fn is_on(known: &Known, part: usize, net: NetId) -> Result<(), String> {
    let pins = &known.design.net(net).pins;
    let is_on = pins.iter().any(|(on, _)| *on == part);
    let (part, net) = (known.part_name(part), known.net_name(net));
    is_on
        .then_some(())
        .ok_or_else(|| format!("{part} has no pin on {net}."))
}

/// What the design says of the net.
fn rail(known: &Known, net: NetId) -> Rail {
    let found = known.rails.iter().find(|rail| rail.net == net).cloned();
    found.unwrap_or(Rail {
        net,
        volts: None,
        source: None,
        loads: vec![],
    })
}
