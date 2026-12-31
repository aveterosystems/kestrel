//! `simulate` for decoupling: the impedance each load sees into a supply from 10 kHz to 1 GHz, against its target.

use ecad_needs::decoupling;
use ecad_sim::{
    Control, Ripple,
    decoupling::{NetworkResult, impedance, target},
};
use serde_json::Value;

use super::{Answer, Known, simulate::why};
use crate::{
    background::on_few_cores,
    simulate::{Said, hertz_text, is_decoupled_load, nanohenries, ohms_text, said},
};

const ABOUT: &str = "Impedance each load sees into the supply, with its capacitors, their copper from the layout, the \
    planes and the regulator. Target is V · ripple / step (Smith et al. 1999), ripple 2 % unless given (AMD UG863). \
    Judged up to where the load's own pins and vias reach the target, above which no capacitor on the board helps.";

pub(super) fn answer(known: &Known, given: &Value) -> Result<Answer, String> {
    let board = &known.design.board;
    let named = given["net"].as_str().unwrap_or_default();
    let supplies = || {
        known
            .rails
            .iter()
            .map(|r| board.nets[r.net.0 as usize].name.to_string())
    };
    let Some(rail) = known.rails.iter().find(|r| {
        let name = &board.nets[r.net.0 as usize].name;
        !named.is_empty() && (&**name == named || name.rsplit('/').next() == Some(named))
    }) else {
        let all: Vec<String> = supplies().collect();
        return Err(format!("Give net, one of the supplies: {}.", all.join(", ")));
    };
    let name = board.nets[rail.net.0 as usize].name.to_string();
    let ripple = ripple_given(known.setup.ripple_of(&name), given)?;
    let mut setup = known.setup.clone();
    setup.ripples.retain(|r| r.net != name);
    setup.ripples.push(ripple.clone());
    let volts = setup.supply_volts(&name).or(rail.volts);
    let step = setup.step_of(&name, volts).map(|(amps, _)| amps);
    let goal = volts.zip(step).map(|(v, s)| target(v, ripple.share(), s));
    let control = Control {
        stop: Some(&known.stop),
        progress: None,
    };
    let mut answer = Answer::new(ABOUT.to_owned());
    answer.text += &match goal {
        Some(goal) => format!("\nTarget {}.", ohms_text(goal)),
        None if volts.is_none() => "\nNo target: give volts.".to_owned(),
        None => "\nNo target: give step_amps, or set loads on the supply.".to_owned(),
    };
    let loads = rail.loads.iter().filter(|part| is_decoupled_load(board, **part));
    let mut worst: Option<f64> = None;
    for &load in loads {
        let reference = board.footprints[load].reference().to_owned();
        let Some(found) = decoupling(board, rail.net, load, rail.source, ripple.regulator()) else {
            continue;
        };
        let result = match on_few_cores(|| impedance(board, &setup, &found.network, &control)) {
            Ok(result) => result,
            Err(failure) => {
                answer.text += &format!("\n- {reference}: {}", why(failure));
                continue;
            }
        };
        let names: Vec<String> = found
            .network
            .capacitors
            .iter()
            .map(|c| board.footprints[c.passed.part].reference().to_owned())
            .collect();
        let (line, peak) = load_line(&reference, &result, &names, goal, ripple.up_to(goal, result.shared));
        answer.text += &line;
        worst = Some(worst.map_or(peak, |w| w.max(peak)));
    }
    answer.figure = worst.map_or(String::new(), ohms_text);
    Ok(answer)
}

/// What is said for this once, on top of what the user set.
fn ripple_given(mut ripple: Ripple, given: &Value) -> Result<Ripple, String> {
    for (which, key, _) in Said::ALL {
        let Some(value) = given["figures"].get(key).filter(|v| !v.is_null()) else {
            continue;
        };
        let Some(value) = value.as_f64() else {
            return Err(format!("{key} is a number."));
        };
        if !said(&mut ripple, which, Some(value)) {
            return Err(format!("{key} {value} is out of range."));
        }
    }
    Ok(ripple)
}

/// One load: its highest impedance where judged, the band over the target, and what carries most at the peak.
fn load_line(load: &str, result: &NetworkResult, names: &[String], goal: Option<f64>, up_to: f64) -> (String, f64) {
    let curve = &result.curve;
    let judged = up_to.min(result.trusted_below.unwrap_or(f64::INFINITY));
    let within: Vec<usize> = (0..curve.hertz.len()).filter(|&i| curve.hertz[i] <= judged).collect();
    let Some(&peak) = within.iter().max_by(|a, b| curve.ohms[**a].total_cmp(&curve.ohms[**b])) else {
        return (
            format!("\n- {load}: nothing to judge below {}.", hertz_text(judged)),
            0.,
        );
    };
    let over: Vec<f64> = goal.map_or(vec![], |g| {
        within
            .iter()
            .filter(|&&i| curve.ohms[i] > g)
            .map(|&i| curve.hertz[i])
            .collect()
    });
    let verdict = match (goal, over.first().zip(over.last())) {
        (Some(_), Some((from, to))) => format!(", over the target from {} to {}", hertz_text(*from), hertz_text(*to)),
        (Some(_), None) => ", under the target".to_owned(),
        (None, _) => String::new(),
    };
    let carriers = (0..curve.shares.len()).max_by(|a, b| curve.shares[*a][peak].total_cmp(&curve.shares[*b][peak]));
    let mut every = names.to_vec();
    every.extend(["the regulator".to_owned(), "the planes".to_owned()]);
    let most = carriers.and_then(|i| {
        Some(format!(
            " {} carries {:.0} % there",
            every.get(i)?,
            curve.shares[i][peak] * 100.
        ))
    });
    let copper = names.iter().zip(&result.copper).map(|(name, l)| match l {
        Some(l) => format!("{name} {}", nanohenries(*l)),
        None => format!("{name} not joined"),
    });
    let line = format!(
        "\n- {load}: up to {}, highest {} at {}{verdict}.{}. Copper to each capacitor: {}; shared {}, right to about {:.0} %.",
        hertz_text(judged),
        ohms_text(curve.ohms[peak]),
        hertz_text(curve.hertz[peak]),
        most.unwrap_or_default(),
        copper.collect::<Vec<_>>().join(", "),
        nanohenries(result.shared),
        result.error * 100.
    );
    (line, curve.ohms[peak])
}
