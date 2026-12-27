//! The answers of the solver in words, each with how sure it is.

use ecad_actions::loads::{assumed, gaps, loads_of};
use ecad_sim::{Heat, Power, Results, Setup};

use super::{
    Answer, Known,
    writing::{listed, trimmed},
};
use crate::{
    design::names::net_short,
    simulate::{MOST_LOST, give_or_take, near, over_heat},
};

/// How many of the worst places are listed.
const PLACES: usize = 6;

/// What a load loses of its supply's voltage.
struct Loss {
    line: String,
    millivolts: f64,
}

pub(super) fn drop(known: &Known, found: &Results, setup: &Setup) -> Answer {
    let Some(power) = &found.power else {
        return Answer::new("There is no answer.".to_owned());
    };
    let mut losses = losses(power, setup);
    losses.sort_by(|a, b| b.millivolts.total_cmp(&a.millivolts));
    let figure = losses
        .first()
        .map_or(String::new(), |worst| format!("{} mV", trimmed(worst.millivolts, 1)));
    let mut out = vec!["Voltage lost on the way to each load and back, most first:".to_owned()];
    out.extend(losses.into_iter().map(|loss| loss.line));
    out.push("Densest current in the copper:".to_owned());
    out.extend(power.worst.iter().take(PLACES).map(|place| {
        let layer = place.layer.map_or("in a hole", |layer| known.design.layer_name(layer));
        let (net, cause) = (known.net_name(place.net), &place.cause);
        format!(
            "- {net}: {} A/mm² {layer}, {}. {cause}",
            trimmed(place.density, 1),
            known.at(place.at)
        )
    }));
    out.push(format!(
        "Lost in the copper altogether: {} mW",
        trimmed(power.loss * 1e3, 1)
    ));
    out.push(format!(
        "Error of the mesh: about {} %. The real board can differ by more.",
        trimmed(power.error * 100., 1)
    ));
    Answer {
        text: out.join("\n"),
        figure,
        ..Answer::default()
    }
}

fn losses(power: &Power, setup: &Setup) -> Vec<Loss> {
    let loads = setup.loads.iter().zip(&power.loads);
    let one = loads.filter_map(|(load, found)| {
        let source = setup
            .sources
            .iter()
            .position(|source| source.from.net == load.from.net)?;
        let volts = power.sources.get(source)?.volts.abs();
        let lost = volts - found.volts.abs();
        let over = match lost / volts > MOST_LOST {
            true => format!(", over the limit of {} %", MOST_LOST * 100.),
            false => String::new(),
        };
        let line = format!(
            "- {} on {}: {} A, {} V reaches it of {} V, {} mV lost ({} %){over}",
            load.from.part,
            net_short(&load.from.net),
            trimmed(found.amps, 3),
            trimmed(found.volts.abs(), 4),
            trimmed(volts, 4),
            trimmed(lost * 1e3, 1),
            trimmed(lost / volts * 100., 2)
        );
        Some(Loss {
            line,
            millivolts: lost * 1e3,
        })
    });
    one.collect()
}

pub(super) fn heat(known: &Known, found: &Results, setup: &Setup) -> Answer {
    let Some(heat) = &found.heat else {
        return Answer::new("There is no answer.".to_owned());
    };
    let mut out = vec![format!(
        "Air at {} °C. {} W from parts and {} W from the copper.",
        setup.air.ambient_c,
        trimmed(heat.from_parts, 2),
        trimmed(heat.from_copper, 3)
    )];
    out.push("Hottest places on the board, with the range they may well be in:".to_owned());
    out.extend(heat.hottest.iter().take(PLACES).map(|place| {
        let layer = known.design.layer_name(place.layer);
        let near = near(&known.design, place.at);
        let over = over_heat(place.celsius, place.within, known.limit);
        let over = over.map_or(String::new(), |over| {
            format!(", {over} the limit of {} °C", known.limit)
        });
        format!(
            "- {} °C on {layer} near {near}, {}{over}",
            give_or_take(place.celsius, place.within),
            known.at(place.at)
        )
    }));
    out.extend(parts(heat));
    let hottest = heat.hottest.first();
    Answer {
        text: out.join("\n"),
        figure: hottest.map_or(String::new(), |place| format!("{:.0} °C", place.celsius)),
        ..Answer::default()
    }
}

fn parts(heat: &Heat) -> Vec<String> {
    let mut parts: Vec<_> = heat.parts.iter().collect();
    parts.sort_by(|a, b| b.hottest.total_cmp(&a.hottest));
    let line = |part: &&ecad_sim::PartResult| {
        let inside = part
            .junction
            .map_or("not known, its thermal figures aren't set".to_owned(), |c| {
                format!("{c:.0} °C")
            });
        format!(
            "- {}: board under it {} °C at the hottest, chip {inside}",
            part.part,
            give_or_take(part.hottest, part.within)
        )
    };
    std::iter::once("Parts:".to_owned())
        .chain(parts.iter().take(30).map(line))
        .collect()
}

/// What the answer rests on.
pub(super) fn notes(known: &Known, found: &Results, setup: &Setup, is_tried: bool) -> String {
    let mut out = String::new();
    let assumed = assumed(&loads_of(&known.design.board));
    let gaps = gaps(&known.design.board, &known.design.schematic, setup);
    if !gaps.is_empty() {
        out += &format!(
            "\nMissing loads, so the figures look better than they are:\n{}",
            gaps.join("\n")
        );
    }
    if !assumed.is_empty() {
        out += &format!("\nAssumed loads: {}", listed(assumed, 12));
    }
    if is_tried {
        out += "\nThis was worked out with figures given for this question. The loads that are set haven't changed.";
    }
    if !found.assumptions.is_empty() {
        out += &format!("\nTaken for granted: {}", listed(&found.assumptions, 12));
    }
    if !found.left_out.is_empty() {
        out += &format!("\nNot looked at: {}", listed(&found.left_out, 12));
    }
    if let Some(words) = &found.unmeasured {
        out += &format!("\n{words}");
    }
    out
}
